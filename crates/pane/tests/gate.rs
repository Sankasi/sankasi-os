use sankasi_pane::protocol::*;
use sankasi_pane::*;

fn r(w: u32, h: u32) -> Rect {
    Rect {
        x: 0,
        y: 0,
        width: w,
        height: h,
    }
}

fn tx(seq: u64, frame: Option<u64>, ops: Vec<Op>) -> Transaction {
    Transaction { seq, frame, ops }
}

fn geo(id: WindowId) -> Op {
    Op::Geometry {
        id,
        rect: r(400, 300),
    }
}

fn reason(rep: &Reply) -> &str {
    match rep {
        Reply::Rejected { reason, .. } => reason,
        Reply::Applied { .. } => "applied",
    }
}

#[test]
fn a_transaction_for_no_tick_in_particular_comes_out_on_the_next_tick() {
    let mut g = Gate::new();
    g.submit(tx(1, None, vec![geo(1)])).unwrap();
    assert_eq!(g.queued(), 1);
    let due = g.tick(1);
    assert_eq!(due.apply.len(), 1);
    assert!(due.refused.is_empty());
    assert_eq!(g.queued(), 0);
    assert!(g.tick(2).apply.is_empty(), "it comes out once");
}

#[test]
fn transactions_come_out_in_the_order_they_went_in() {
    let mut g = Gate::new();
    for s in 1..=3 {
        g.submit(tx(s, None, vec![geo(s)])).unwrap();
    }
    let seqs: Vec<u64> = g.tick(5).apply.iter().map(|t| t.seq).collect();
    assert_eq!(seqs, [1, 2, 3]);
}

#[test]
fn a_sequence_number_only_goes_forward() {
    let mut g = Gate::new();
    g.submit(tx(5, None, vec![geo(1)])).unwrap();
    let e = g.submit(tx(5, None, vec![geo(1)])).unwrap_err();
    assert_eq!(reason(&e), "sequence number is not past the last one");
    assert!(g.submit(tx(4, None, vec![geo(1)])).is_err());
    assert!(g.submit(tx(6, None, vec![geo(1)])).is_ok());
    assert_eq!(g.queued(), 2, "the refused ones were not queued");
}

#[test]
fn an_empty_or_oversized_or_doubled_transaction_is_refused() {
    let mut g = Gate::new();
    assert_eq!(
        reason(&g.submit(tx(1, None, vec![])).unwrap_err()),
        "no changes"
    );
    let many: Vec<Op> = (0..=MAX_OPS as u64).map(geo).collect();
    assert_eq!(
        reason(&g.submit(tx(2, None, many)).unwrap_err()),
        "too many changes"
    );
    let ok_many: Vec<Op> = (0..MAX_OPS as u64).map(geo).collect();
    assert!(
        g.submit(tx(3, None, ok_many)).is_ok(),
        "exactly the limit is fine"
    );
    let twice = vec![
        geo(7),
        Op::Visible {
            id: 7,
            visible: true,
        },
        geo(7),
    ];
    assert_eq!(
        reason(&g.submit(tx(4, None, twice)).unwrap_err()),
        "a window's geometry is changed twice"
    );
    // the same window in other kinds of change is fine
    assert!(g
        .submit(tx(5, None, vec![geo(7), Op::Focus { id: Some(7) }]))
        .is_ok());
}

#[test]
fn a_refused_transaction_does_not_use_up_its_sequence_number() {
    let mut g = Gate::new();
    assert!(g.submit(tx(1, None, vec![])).is_err());
    assert!(
        g.submit(tx(1, None, vec![geo(1)])).is_ok(),
        "seq 1 was never accepted"
    );
}

#[test]
fn one_made_for_a_tick_that_has_passed_is_stale() {
    let mut g = Gate::new();
    g.tick(10);
    let e = g.submit(tx(1, Some(9), vec![geo(1)])).unwrap_err();
    assert!(reason(&e).starts_with("stale"));
    assert!(
        g.submit(tx(2, Some(10), vec![geo(1)])).is_ok(),
        "the current tick is not stale"
    );
}

#[test]
fn one_made_for_a_later_tick_waits_and_one_that_missed_its_tick_is_refused() {
    let mut g = Gate::new();
    g.submit(tx(1, Some(5), vec![geo(1)])).unwrap();
    g.submit(tx(2, Some(3), vec![geo(2)])).unwrap();
    g.submit(tx(3, None, vec![geo(3)])).unwrap();
    let due = g.tick(3);
    assert_eq!(due.apply.iter().map(|t| t.seq).collect::<Vec<_>>(), [2, 3]);
    assert!(due.refused.is_empty());
    assert_eq!(g.queued(), 1, "seq 1 waits for tick 5");
    assert!(g.tick(4).apply.is_empty());
    // tick 5 is skipped (the display went from 4 to 6): seq 1 missed its tick
    g.submit(tx(4, Some(6), vec![geo(4)])).unwrap();
    let due = g.tick(6);
    assert_eq!(due.apply.iter().map(|t| t.seq).collect::<Vec<_>>(), [4]);
    assert_eq!(due.refused.len(), 1);
    assert!(matches!(due.refused[0], Reply::Rejected { seq: 1, .. }));
}

#[test]
fn ticks_only_go_forward() {
    let mut g = Gate::new();
    g.tick(8);
    g.tick(3);
    assert_eq!(g.frame(), 8);
}

#[test]
fn the_queue_is_bounded() {
    let mut g = Gate::new();
    for s in 1..=MAX_QUEUED as u64 {
        g.submit(tx(s, Some(100), vec![geo(s)])).unwrap();
    }
    let e = g
        .submit(tx(MAX_QUEUED as u64 + 1, Some(100), vec![geo(1)]))
        .unwrap_err();
    assert_eq!(reason(&e), "the queue is full");
}

#[test]
fn raise_puts_the_named_windows_on_top_in_order_and_keeps_the_rest_below() {
    let mut m = PaneModel::new();
    for id in [1, 2, 3, 4, 5] {
        m.note_focus(id);
    } // newest first: 5 4 3 2 1
    m.raise(&[2, 4]); // 2 below 4, both above the rest
    assert_eq!(m.mru(), [4, 2, 5, 3, 1]);
    let rev = m.revision();
    m.raise(&[2, 4]);
    assert_eq!(
        m.revision(),
        rev,
        "raising what is already on top changes nothing"
    );
    m.raise(&[9, 9, 4]);
    assert_eq!(
        m.mru()[..2],
        [4, 9],
        "a repeated id counts once; a window never focused joins the order"
    );
}
