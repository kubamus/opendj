//! Control-click is a right-click on a Mac.
//!
//! macOS has no right button of its own: a one-button mouse, a trackpad
//! set to "Click in bottom right corner" off, or a hand used to it, makes a
//! secondary click by holding Control and clicking. AppKit apps treat that
//! as a right-click, but winit hands it over as a plain left press with
//! Control held, and Slint passes it on as one. So every place that opens a
//! menu on `PointerEventButton.right` took it as a normal click instead.
//!
//! Here, on a Mac, a left press made while Control is held goes to Slint as
//! a right press, and its release as a right release, before any element
//! sees it. Every right-click menu in the skin then answers Control-click
//! too, without each one checking for it.

use slint::platform::{PointerEventButton, WindowEvent as SlintEvent};
use slint::winit_030::winit::event::{ElementState, MouseButton, WindowEvent};
use slint::winit_030::EventResult;
use slint::LogicalPosition;

/// What to do with a winit event.
#[derive(Debug, PartialEq)]
enum Step {
    /// Hand it to Slint unchanged.
    Pass,
    /// Swallow it and give Slint a right press here instead.
    RightPress(LogicalPosition),
    /// Swallow it and give Slint a right release here instead.
    RightRelease(LogicalPosition),
}

/// Turns Control + left-click into right-click for one window.
pub struct ControlClick {
    /// Off outside macOS, where Control-click means Control-click.
    enabled: bool,
    control: bool,
    /// The cursor in logical pixels, from the last move.
    cursor: LogicalPosition,
    /// A left press went over as a right one, so its release does too.
    turned: bool,
}

impl Default for ControlClick {
    fn default() -> Self {
        Self::new(cfg!(target_os = "macos"))
    }
}

impl ControlClick {
    fn new(enabled: bool) -> Self {
        Self {
            enabled,
            control: false,
            cursor: LogicalPosition::new(0.0, 0.0),
            turned: false,
        }
    }

    /// Call from the window's winit event filter, before anything else
    /// that reads mouse buttons; returns what the filter should return.
    pub fn window_event(&mut self, window: &slint::Window, event: &WindowEvent) -> EventResult {
        match self.step(event, window.scale_factor() as f64) {
            Step::Pass => EventResult::Propagate,
            Step::RightPress(position) => {
                window.dispatch_event(SlintEvent::PointerPressed {
                    position,
                    button: PointerEventButton::Right,
                });
                EventResult::PreventDefault
            }
            Step::RightRelease(position) => {
                window.dispatch_event(SlintEvent::PointerReleased {
                    position,
                    button: PointerEventButton::Right,
                });
                EventResult::PreventDefault
            }
        }
    }

    fn step(&mut self, event: &WindowEvent, scale: f64) -> Step {
        if !self.enabled {
            return Step::Pass;
        }
        match event {
            WindowEvent::ModifiersChanged(m) => self.control = m.state().control_key(),
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(scale);
                self.cursor = LogicalPosition::new(p.x, p.y);
            }
            WindowEvent::Focused(false) => self.control = false,
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed if self.control && !self.turned => {
                    self.turned = true;
                    return Step::RightPress(self.cursor);
                }
                // Let go of Control mid-click: the release still matches the press.
                ElementState::Released if self.turned => {
                    self.turned = false;
                    return Step::RightRelease(self.cursor);
                }
                _ => {}
            },
            _ => {}
        }
        Step::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::winit_030::winit::dpi::PhysicalPosition;
    use slint::winit_030::winit::event::{DeviceId, Modifiers};
    use slint::winit_030::winit::keyboard::ModifiersState;

    fn modifiers(state: ModifiersState) -> WindowEvent {
        WindowEvent::ModifiersChanged(Modifiers::from(state))
    }

    fn moved(x: f64, y: f64) -> WindowEvent {
        WindowEvent::CursorMoved {
            device_id: DeviceId::dummy(),
            position: PhysicalPosition::new(x, y),
        }
    }

    fn left(state: ElementState) -> WindowEvent {
        WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state,
            button: MouseButton::Left,
        }
    }

    #[test]
    fn control_click_becomes_right_click() {
        let mut c = ControlClick::new(true);
        assert_eq!(c.step(&moved(200.0, 100.0), 2.0), Step::Pass);
        assert_eq!(c.step(&modifiers(ModifiersState::CONTROL), 2.0), Step::Pass);
        let at = LogicalPosition::new(100.0, 50.0);
        assert_eq!(
            c.step(&left(ElementState::Pressed), 2.0),
            Step::RightPress(at)
        );
        // Control let go before the button: the release still goes as right.
        assert_eq!(c.step(&modifiers(ModifiersState::empty()), 2.0), Step::Pass);
        assert_eq!(
            c.step(&left(ElementState::Released), 2.0),
            Step::RightRelease(at)
        );
        // A plain click afterwards stays a left click.
        assert_eq!(c.step(&left(ElementState::Pressed), 2.0), Step::Pass);
        assert_eq!(c.step(&left(ElementState::Released), 2.0), Step::Pass);
    }

    #[test]
    fn other_modifiers_and_real_right_clicks_pass() {
        let mut c = ControlClick::new(true);
        c.step(
            &modifiers(ModifiersState::SUPER | ModifiersState::SHIFT),
            1.0,
        );
        assert_eq!(c.step(&left(ElementState::Pressed), 1.0), Step::Pass);
        let right = WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state: ElementState::Pressed,
            button: MouseButton::Right,
        };
        c.step(&modifiers(ModifiersState::CONTROL), 1.0);
        assert_eq!(c.step(&right, 1.0), Step::Pass);
    }

    #[test]
    fn off_outside_macos() {
        let mut c = ControlClick::new(false);
        c.step(&modifiers(ModifiersState::CONTROL), 1.0);
        assert_eq!(c.step(&left(ElementState::Pressed), 1.0), Step::Pass);
    }

    #[test]
    fn losing_focus_forgets_control() {
        let mut c = ControlClick::new(true);
        c.step(&modifiers(ModifiersState::CONTROL), 1.0);
        c.step(&WindowEvent::Focused(false), 1.0);
        assert_eq!(c.step(&left(ElementState::Pressed), 1.0), Step::Pass);
    }
}
