//! `sankasi-crash-uploader`: sends the queued crash reports (a system service; `--once` makes one pass and exits). It tries every 30 seconds, so
//! the first report goes within a minute of the network coming back; failures back off 1 minute, 5 minutes, 30 minutes and 2 hours.

use sankasi_crash_report::{process_queue, queue::Queue, upload};

fn main() {
    let once = std::env::args().any(|a| a == "--once");
    let transport = upload::TlsTransport::new(Vec::new());
    let queue = Queue::system();
    loop {
        let url = upload::endpoint();
        let run = process_queue(&queue, &transport, &upload::NetworkManagerNetwork, url.as_deref(), sankasi_crash_report::now_secs());
        if run.sent + run.failed + run.dropped > 0 {
            eprintln!("sankasi-crash-uploader: sent {} failed {} dropped {} (queue {})", run.sent, run.failed, run.dropped, queue.count());
        }
        if once {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}
