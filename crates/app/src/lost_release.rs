//! A button release the compositor kept.
//!
//! On Wayland a pointer stays with the window it pressed in until the
//! button comes up, unless the compositor takes it for itself: a window
//! move (the top bar's `drag-window`), a resize, a shortcut. KWin then sends
//! a pointer leave with the button still down and keeps the release. Slint's
//! winit backend ignores a leave while a button is down, because on X11 the
//! release still follows, so the press it saw stays a grab: after a move
//! the top bar kept it, the next click anywhere went to the top bar and
//! moved the window again, and a track drag never ended. So on Wayland that
//! leave reaches Slint as the pointer leaving, which ends the grab and any
//! drag in the window without a drop.
//!
//! `TrackDrag.active` and `InstrumentsUi.dragging` follow their drag
//! source's `dragging`, and the source can be gone before the drag ends
//! (the track list was rebuilt under it): every deck then stayed outlined.
//! Slint ends any drag in the window on a left release, so they are cleared
//! after one too, on every platform: only the grab handling is Wayland's.

use std::rc::Rc;
use std::time::Duration;

use slint::platform::WindowEvent as SlintEvent;
use slint::winit_030::winit::event::{ElementState, MouseButton, WindowEvent};
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Timer};

use crate::{AppWindow, InstrumentsUi, MiniPlayer, TrackDrag};

/// What to do after a winit event.
#[derive(Debug, PartialEq)]
enum Step {
    Pass,
    /// Any drag in the window is over once Slint has the event.
    EndDrags,
    /// The compositor kept the release: Slint hears the pointer left.
    Cancel,
}

#[derive(Default)]
pub struct LostRelease {
    /// The main window, whose drag flags a release clears; `None` for the
    /// mini player.
    app: Option<slint::Weak<AppWindow>>,
    /// Tells this window the pointer left; `None` only in the tests.
    exit: Option<Rc<dyn Fn()>>,
    /// A button is down as Slint's winit backend sees it: any press sets
    /// it and any release clears it, as there.
    down: bool,
    /// Known once the window exists.
    wayland: Option<bool>,
}

impl LostRelease {
    pub fn new(app: &AppWindow) -> Self {
        Self {
            app: Some(app.as_weak()),
            exit: Some(exit_of(app)),
            ..Self::default()
        }
    }

    pub fn for_mini_player(mini: &MiniPlayer) -> Self {
        Self {
            exit: Some(exit_of(mini)),
            ..Self::default()
        }
    }

    /// Call from the window's winit event filter with every event that goes
    /// on to Slint.
    pub fn window_event(&mut self, window: &slint::Window, event: &WindowEvent) {
        let wayland = matches!(event, WindowEvent::CursorLeft { .. }) && self.on_wayland(window);
        match self.step(event, wayland) {
            Step::Pass => {}
            Step::EndDrags => self.end_drags(),
            Step::Cancel => {
                self.pointer_exited();
                self.end_drags();
            }
        }
    }

    fn step(&mut self, event: &WindowEvent, wayland: bool) -> Step {
        match event {
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            } => self.down = true,
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button,
                ..
            } => {
                self.down = false;
                if *button == MouseButton::Left {
                    return Step::EndDrags;
                }
            }
            // `down` stays set, as the backend's does, so every leave until
            // the next release is passed on.
            WindowEvent::CursorLeft { .. } if self.down && wayland => return Step::Cancel,
            _ => {}
        }
        Step::Pass
    }

    fn on_wayland(&mut self, window: &slint::Window) -> bool {
        if let Some(wayland) = self.wayland {
            return wayland;
        }
        let wayland = window.with_winit_window(|w| {
            matches!(
                w.window_handle().map(|h| h.as_raw()),
                Ok(RawWindowHandle::Wayland(_))
            )
        });
        self.wayland = wayland;
        wayland.unwrap_or(false)
    }

    /// Tells Slint the pointer left, from a timer: the backend holds back
    /// a move until the next event, and one sent after the exit would bring
    /// hover back.
    fn pointer_exited(&self) {
        let Some(exit) = self.exit.clone() else {
            return;
        };
        Timer::single_shot(Duration::ZERO, move || exit());
    }

    /// Clears the drag flags after Slint has handled the event, so a drop
    /// still sees them.
    fn end_drags(&self) {
        let Some(app) = self.app.as_ref().and_then(|app| app.upgrade()) else {
            return;
        };
        if !app.global::<TrackDrag>().get_active() && !app.global::<InstrumentsUi>().get_dragging()
        {
            return;
        }
        let app = app.as_weak();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(app) = app.upgrade() {
                app.global::<TrackDrag>().set_active(false);
                app.global::<InstrumentsUi>().set_dragging(false);
            }
        });
    }
}

fn exit_of<C: ComponentHandle + 'static>(component: &C) -> Rc<dyn Fn()> {
    let weak = component.as_weak();
    Rc::new(move || {
        if let Some(component) = weak.upgrade() {
            component.window().dispatch_event(SlintEvent::PointerExited);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::winit_030::winit::event::DeviceId;

    fn button(button: MouseButton, state: ElementState) -> WindowEvent {
        WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state,
            button,
        }
    }

    fn left() -> WindowEvent {
        WindowEvent::CursorLeft {
            device_id: DeviceId::dummy(),
        }
    }

    fn tracker() -> LostRelease {
        LostRelease {
            wayland: Some(true),
            ..LostRelease::default()
        }
    }

    #[test]
    fn a_leave_with_the_button_down_on_wayland_cancels_the_grab() {
        let mut t = tracker();
        // The top bar's press starts a window move; KWin takes the pointer
        // and keeps the release.
        t.step(&button(MouseButton::Left, ElementState::Pressed), false);
        assert_eq!(t.step(&left(), true), Step::Cancel);
        // Back in the window without a release: a leave still cancels.
        assert_eq!(t.step(&left(), true), Step::Cancel);
        // The next click is an ordinary one.
        t.step(&button(MouseButton::Left, ElementState::Pressed), false);
        assert_eq!(
            t.step(&button(MouseButton::Left, ElementState::Released), false),
            Step::EndDrags
        );
        assert_eq!(t.step(&left(), true), Step::Pass);
    }

    #[test]
    fn x11_keeps_the_grab_through_a_leave() {
        let mut t = tracker();
        t.step(&button(MouseButton::Left, ElementState::Pressed), false);
        // Dragged out of the window: the release still comes.
        assert_eq!(t.step(&left(), false), Step::Pass);
        assert_eq!(
            t.step(&button(MouseButton::Left, ElementState::Released), false),
            Step::EndDrags
        );
    }

    #[test]
    fn any_button_counts_as_down_but_only_left_ends_drags() {
        let mut t = tracker();
        t.step(&button(MouseButton::Right, ElementState::Pressed), false);
        assert_eq!(t.step(&left(), true), Step::Cancel);
        assert_eq!(
            t.step(&button(MouseButton::Right, ElementState::Released), false),
            Step::Pass
        );
        assert_eq!(t.step(&left(), true), Step::Pass);
    }
}
