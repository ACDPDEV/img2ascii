use futures::stream;
use tokio::time::{self, Duration};

use crate::tui::Event;

/// Create a merged event stream: crossterm key events + 100 ms tick.
pub fn event_stream() -> impl futures::Stream<Item = Event> {
    let crossterm_events = stream::unfold((), |()| async {
        loop {
            // Blocking read in a spawned_blocking thread so we don't block the async runtime
            let evt = tokio::task::spawn_blocking(|| {
                crossterm::event::read().ok()
            })
            .await
            .ok()
            .flatten();

            if let Some(evt) = evt {
                if let crossterm::event::Event::Key(key) = evt {
                    return Some((Event::Key(key), ()));
                }
                // Ignore mouse/resize events
            }
        }
    });

    let ticks = stream::unfold((), |()| async {
        time::sleep(Duration::from_millis(100)).await;
        Some((Event::Tick, ()))
    });

    stream::select(crossterm_events, ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_variant_exists() {
        // Ensure Event variants compile
        let _ = Event::Tick;
    }
}
