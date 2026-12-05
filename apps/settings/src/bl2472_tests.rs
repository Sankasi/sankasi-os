//! BL2472: the print queue in Settings > Printers: a row per unfinished job with id, document, owner, pages and state, a Cancel button on
//! each, and cancelling removes the job from the list within a second. Against a fake IPP server (the build hosts have no cupsd) that
//! speaks real IPP over loopback.
use crate::pane_clicks::{click, open, redraw};
use crate::panels::hits::{self, Act};
use crate::printers::{self, FakeCups};
use sankasi_print::ipp::{self, Endpoint, Group, Message, Value};
use sankasi_print::queue;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Cups {
    /// (id, name, user, pages, state)
    jobs: Vec<(i32, String, String, i32, i32)>,
    next: i32,
}

fn op_attr(req: &Message, name: &str) -> Option<Value> {
    req.groups_of(ipp::TAG_OPERATION).next()?.get(name)?.values.first().cloned()
}

fn answer(req: &Message, cups: &Arc<Mutex<Cups>>) -> Message {
    let mut c = cups.lock().unwrap();
    let mut resp = Message::request(0, req.request_id).with_operation(vec![("status-message", Value::Text("successful-ok".into()))]);
    match req.code {
        ipp::OP_PRINT_JOB => {
            c.next += 1;
            let id = c.next;
            let name = op_attr(req, "job-name").and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
            let user = op_attr(req, "requesting-user-name").and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
            c.jobs.push((id, name, user, (req.data.len() / 1000).max(1) as i32, 3));
            resp.groups.push(Group::new(ipp::TAG_JOB).with("job-id", vec![Value::Integer(id)]));
        }
        ipp::OP_GET_JOBS => {
            for (id, name, user, pages, state) in c.jobs.iter().filter(|j| (3..=6).contains(&j.4) || j.4 == 8) {
                resp.groups.push(
                    Group::new(ipp::TAG_JOB)
                        .with("job-id", vec![Value::Integer(*id)])
                        .with("job-name", vec![Value::Text(name.clone())])
                        .with("job-originating-user-name", vec![Value::Text(user.clone())])
                        .with("job-state", vec![Value::Enum(*state)])
                        .with("job-impressions", vec![Value::Integer(*pages)]),
                );
            }
        }
        ipp::OP_CANCEL_JOB => {
            let id = op_attr(req, "job-id").and_then(|v| v.as_int()).unwrap_or(-1);
            match c.jobs.iter_mut().find(|j| j.0 == id) {
                Some(j) => j.4 = 7,
                None => resp.code = 0x0406,
            }
        }
        _ => resp.code = 0x0501,
    }
    resp
}

fn serve(cups: Arc<Mutex<Cups>>) -> Endpoint {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let cups = cups.clone();
            std::thread::spawn(move || {
                let mut buf = vec![];
                let mut tmp = [0u8; 8192];
                let end = loop {
                    let n = s.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break p;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..end]).to_string();
                let len: usize = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
                let mut body = buf[end + 4..].to_vec();
                while body.len() < len {
                    let n = s.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&tmp[..n]);
                }
                let out = answer(&Message::decode(&body).unwrap(), &cups).encode();
                let mut r = format!("HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len()).into_bytes();
                r.extend_from_slice(&out);
                let _ = s.write_all(&r);
            });
        }
    });
    Endpoint::Tcp(addr)
}

#[test]
fn the_queue_rows_show_each_job_and_cancel_removes_one_within_a_second() {
    let cups = Arc::new(Mutex::new(Cups::default()));
    let ep = serve(cups.clone());
    let mut fake = FakeCups::new();
    crate::printers::CupsBackend::add_printer(&mut fake, "HP_LaserJet_Pro", "ipp://10.0.0.1/ipp/print", "HP LaserJet Pro").unwrap();
    printers::install_fake(fake);
    printers::install_ipp(ep.clone());
    let ids: Vec<u32> = [("Quarterly report.pdf", "ada", 3000usize), ("Invoice 114.pdf", "grace", 1000), ("Slides.odp", "ada", 9000)]
        .into_iter()
        .map(|(n, u, size)| queue::submit(&ep, "HP_LaserJet_Pro", u, n, vec![0u8; size]).unwrap())
        .collect();
    cups.lock().unwrap().jobs[2].4 = 4; // the third is held
    printers::install_ipp(ep); // forget the queue as read before

    let mut s = open("Printers");
    let jobs = printers::queue();
    assert_eq!(jobs.iter().map(|j| j.job.id).collect::<Vec<_>>(), ids);
    let lines: Vec<(String, String)> = jobs.iter().map(|j| j.lines()).collect();
    assert_eq!(lines[0], ("#1 Quarterly report.pdf".to_string(), "ada \u{b7} 3 pages \u{b7} Pending \u{b7} HP_LaserJet_Pro".to_string()));
    assert_eq!(lines[1].1, "grace \u{b7} 1 page \u{b7} Pending \u{b7} HP_LaserJet_Pro");
    assert!(lines[2].1.contains("Held"), "{:?}", lines[2]);
    // one Cancel button per job, each registered where it is drawn
    let cancels: Vec<Act> = hits::all().iter().map(|h| h.act.clone()).filter(|a| matches!(a, Act::PrinterCancelJob(..))).collect();
    assert_eq!(cancels, ids.iter().map(|id| Act::PrinterCancelJob("HP_LaserJet_Pro".into(), *id)).collect::<Vec<_>>());

    // cancel the middle one by clicking its button
    let started = Instant::now();
    assert!(click(&mut s, &Act::PrinterCancelJob("HP_LaserJet_Pro".into(), ids[1])));
    redraw(&s);
    assert!(started.elapsed() < Duration::from_secs(1), "took {:?}", started.elapsed());
    let after: Vec<u32> = printers::queue().iter().map(|j| j.job.id).collect();
    assert_eq!(after, [ids[0], ids[2]], "the cancelled job is gone from the list");
    let still: Vec<u32> = hits::all().iter().filter_map(|h| if let Act::PrinterCancelJob(_, id) = &h.act { Some(*id) } else { None }).collect();
    assert_eq!(still, [ids[0], ids[2]], "and its button");
    assert_eq!(cups.lock().unwrap().jobs[1].4, 7, "the server holds it as canceled");
    printers::remove_ipp();
    printers::remove_fake();
}

#[test]
fn with_no_jobs_there_is_no_queue_section_and_with_no_printers_cups_is_not_asked() {
    printers::install_fake(FakeCups::new());
    printers::install_ipp(Endpoint::Tcp("127.0.0.1:1".into()));
    let started = Instant::now();
    let _s = open("Printers");
    assert!(printers::queue().is_empty());
    assert!(hits::all().iter().all(|h| !matches!(h.act, Act::PrinterCancelJob(..))));
    assert!(started.elapsed() < Duration::from_secs(1));
    printers::remove_ipp();
    printers::remove_fake();
}
