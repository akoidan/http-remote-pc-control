use std::f64::consts::PI;

use anyhow::Result;
use native::{MouseButton, MousePosition};
use tracing::{debug, info};

use crate::error::ApiError;
use crate::mouse::dto::{MouseClickRequest, MouseMoveHumanRequest, MousePositionRR, MouseScrollRequest};
use crate::run::run;
use crate::{NativeThread, Random, sleep};

#[derive(Clone)]
pub struct MouseService {
    native: NativeThread,
    random: Random,
}

impl MouseService {
    pub fn new(native: NativeThread, random: Random) -> Self {
        Self { native, random }
    }

    pub async fn move_left_click(&self, position: MousePositionRR) -> Result<(), ApiError> {
        let work = self.native.run(move |native| {
            native.set_mouse_position(pixels(position.x, position.y))?;
            native.set_mouse_button_to_state(MouseButton::Left, true)?;
            native.set_mouse_button_to_state(MouseButton::Left, false)
        });
        run("moveLeftClick", (position,), work).await
    }

    pub async fn set_mouse_position(&self, position: MousePositionRR) -> Result<(), ApiError> {
        run("setMousePosition", (position,), self.move_to(position.x, position.y)).await
    }

    pub async fn get_position(&self) -> Result<MousePositionRR, ApiError> {
        run("getPosition", [(); 0], async {
            let position = self.native.run(|native| native.get_mouse_position()).await?;
            Ok(MousePositionRR { x: position.x.into(), y: position.y.into() })
        })
        .await
    }

    pub async fn click(&self, body: MouseClickRequest) -> Result<(), ApiError> {
        let button = body.button.into();
        let work = self.native.run(move |native| {
            native.set_mouse_button_to_state(button, true)?;
            native.set_mouse_button_to_state(button, false)
        });
        run("click", (&body,), work).await
    }

    pub async fn scroll(&self, body: MouseScrollRequest) -> Result<(), ApiError> {
        let (direction, steps) = (body.direction.into(), body.steps);
        run("scroll", (&body,), self.native.run(move |native| native.scroll(direction, steps))).await
    }

    pub async fn mouse_move_human(&self, event: MouseMoveHumanRequest) -> Result<(), ApiError> {
        run("mouseMoveHuman", (&event,), async {
            info!("Mouse human: \x1b[35m[{},{}]", event.x, event.y);
            let start = self.native.run(|native| native.get_mouse_position()).await?;
            let (x1, y1) = (f64::from(start.x), f64::from(start.y));
            let x2 = event.x + round(self.deviation() * f64::from(event.destination_random_x));
            let y2 = event.y + round(self.deviation() * f64::from(event.destination_random_y));

            let distance = (x2 - x1).hypot(y2 - y1);
            let steps = round(distance / f64::from(event.pixels_per_iteration)).max(3.0);
            let deviation = event.curve_intensity_deviation * event.curve_intensity;
            let curve = (event.curve_intensity + self.deviation() * deviation).clamp(0.1, 1.0);
            debug!("Mouse human: \x1b[35m[{x1},{y1}] -> [{x2},{y2}] in {steps} steps with curve intensity {curve:.2}");

            for i in 1..steps as u32 {
                let (x, y) = self.curve_point(f64::from(i) / steps, (x1, y1), (x2, y2), curve);
                self.move_to(round(x), round(y)).await?;
                sleep(event.delay_between_iterations.into()).await;
            }
            // the target exactly
            self.move_to(x2, y2).await
        })
        .await
    }

    async fn move_to(&self, x: f64, y: f64) -> Result<()> {
        self.native.run(move |native| native.set_mouse_position(pixels(x, y))).await
    }

    /// -1..1
    fn deviation(&self) -> f64 {
        (self.random)() * 2.0 - 1.0
    }

    fn curve_point(&self, t: f64, (x1, y1): (f64, f64), (x2, y2): (f64, f64), curve: f64) -> (f64, f64) {
        let (dx, dy) = (x2 - x1, y2 - y1);
        let offset = dx.hypot(dy) * (0.1 + curve * 0.4) * (0.9 + 0.2 * (self.random)());
        // depends on the position, so it doesn't always bend to the same side
        let direction = if (x1 + y1) % 2.0 > 1.0 { 1.0 } else { -1.0 };
        let angle = dy.atan2(dx) + direction * PI / 4.0;
        let control = (x1 + dx * 0.5 + angle.cos() * offset, y1 + dy * 0.5 + angle.sin() * offset);
        let t = ease_in_out(t);
        (quad_bezier(x1, control.0, x2, t), quad_bezier(y1, control.1, y2, t))
    }
}

/// Cuts off fractions.
fn pixels(x: f64, y: f64) -> MousePosition {
    MousePosition { x: x as i32, y: y as i32 }
}

/// `Math.round`, -2.5 becomes -2.
fn round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn quad_bezier(p0: f64, p1: f64, p2: f64, t: f64) -> f64 {
    let mt = 1.0 - t;
    mt * mt * p0 + 2.0 * mt * t * p1 + t * t * p2
}

/// Robert Penner's easing equation: slow at the start and the end, fast in the middle.
fn ease_in_out(t: f64) -> f64 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}
