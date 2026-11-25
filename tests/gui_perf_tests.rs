//! Performance regression tests for the GUI list screens.
//!
//! A real Storygraph to-read list is ~700-750 rows, and a sync emits one
//! SyncEvent per row per phase. Before the list screens were virtualized,
//! every event re-rendered every row: measured ~227ms per render (debug
//! build, headless) for 750 rows, i.e. minutes of blocked main thread per
//! sync, making the list impossible to scroll. These tests keep per-render
//! cost bounded so the list stays interactive while syncing.
use gpui::{Entity, TestAppContext, VisualTestContext};
use sg_to_gd::app::Screen;
use sg_to_gd::gui::AppView;
use sg_to_gd::sync::{PlanAction, PlanItem, RowState, SyncEvent};
use std::time::{Duration, Instant};

fn boot(cx: &mut TestAppContext) -> (Entity<AppView>, &mut VisualTestContext) {
    cx.update(gpui_component::init);
    cx.add_window_view(|_window, _cx| AppView::new())
}

fn setup_sync_screen(view: &Entity<AppView>, cx: &mut VisualTestContext, n: usize) {
    view.update(cx, |v, cx| {
        let app = v.app_mut();
        app.screen = Screen::Sync;
        app.sync_running = true;
        app.sync_rows = vec![RowState::Queued; n];
        app.plan_items = (0..n)
            .map(|i| PlanItem {
                source_index: i,
                isbn: format!("978000000{:04}", i),
                title: Some(format!("Book number {} with a reasonably long title", i)),
                author: Some("Some Author".into()),
                action: PlanAction::Skip {
                    reason: "already on a shelf".into(),
                },
                selected: false,
            })
            .collect();
        cx.notify();
    });
}

/// One render of the Sync screen with a realistic row count must stay well
/// under a frame budget; 50ms is a generous bound (pre-fix: ~227ms in debug).
#[gpui::test]
fn sync_screen_render_stays_fast_with_many_rows(cx: &mut TestAppContext) {
    let (view, cx) = boot(cx);
    let n = 750;
    setup_sync_screen(&view, cx, n);
    cx.run_until_parked();

    // Warmup render.
    view.update(cx, |_, cx| cx.notify());
    let _ = cx.refresh();
    cx.run_until_parked();

    let renders = 10;
    let t0 = Instant::now();
    for _ in 0..renders {
        view.update(cx, |_, cx| cx.notify());
        let _ = cx.refresh();
        cx.run_until_parked();
    }
    let per_render = t0.elapsed() / renders as u32;
    assert!(
        per_render < Duration::from_millis(50),
        "sync screen render with {} rows took {:?} per render (budget 50ms)",
        n,
        per_render
    );
}

/// Feeding sync events one per frame (as they arrive during a live sync) must
/// not block the main thread for long per event.
#[gpui::test]
fn sync_events_one_per_frame_stay_fast(cx: &mut TestAppContext) {
    let (view, cx) = boot(cx);
    let n = 750;
    setup_sync_screen(&view, cx, n);
    cx.run_until_parked();

    let events = 50;
    let t0 = Instant::now();
    for i in 0..events {
        view.update(cx, |v, cx| {
            v.app_mut().apply_sync_event(SyncEvent::Progress {
                index: i,
                state: RowState::Resolving,
            });
            cx.notify();
        });
        let _ = cx.refresh();
        cx.run_until_parked();
    }
    let per_event = t0.elapsed() / events as u32;
    assert!(
        per_event < Duration::from_millis(50),
        "{} sync events one per frame took {:?} per event (budget 50ms)",
        events,
        per_event
    );
}
