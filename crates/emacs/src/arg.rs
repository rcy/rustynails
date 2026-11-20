//! Emacs universal/numeric arguments (`C-u`, `M-<digit>`, `M--`).

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A numeric argument being built with `C-u`, `M-<digit>`, or `M--`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgState {
    /// Unsigned magnitude.
    pub magnitude: u32,
    /// `+1` or `-1`.
    pub sign: i32,
    /// Whether a digit has been typed (so further digits append rather than
    /// replace the initial `C-u`/`M--` value).
    pub digits: bool,
}

impl ArgState {
    /// The signed value, clamped to `i32`.
    pub fn value(self) -> i32 {
        let mag = self.magnitude.min(i32::MAX as u32) as i32;
        self.sign * mag
    }

    /// Emacs's `universal-argument--description`: a bare `C-u` for 4, repeated
    /// `C-u` words for its powers, and explicit numbers for typed arguments.
    pub fn description(self) -> String {
        if self.digits {
            return format!("C-u {}", self.value());
        }
        if self.sign < 0 {
            return if self.magnitude == 1 {
                "C-u -".to_string()
            } else {
                format!("C-u -{}", self.magnitude)
            };
        }
        let mut n = self.magnitude;
        let mut description = String::from("C-u");
        while n > 4 && n.is_multiple_of(4) {
            description.push_str(" C-u");
            n /= 4;
        }
        if n == 4 {
            description
        } else {
            format!("C-u {n}")
        }
    }
}

/// Handle a key that builds the universal argument. Returns `true` when the
/// key was consumed.
pub fn handle_key(arg: &mut Option<ArgState>, key: KeyEvent, ctrl: bool) -> bool {
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        // C-u: default 4, and each additional C-u multiplies by 4.
        KeyCode::Char('u') if ctrl => {
            let arg = arg.get_or_insert(ArgState {
                magnitude: 1,
                sign: 1,
                digits: false,
            });
            arg.magnitude = arg.magnitude.saturating_mul(4);
            true
        }
        // M--: negative argument (default -1), or flip the sign.
        KeyCode::Char('-') if alt => {
            match arg {
                Some(arg) => arg.sign = -arg.sign,
                None => {
                    *arg = Some(ArgState {
                        magnitude: 1,
                        sign: -1,
                        digits: false,
                    })
                }
            }
            true
        }
        // A bare `-` while building an argument flips the sign.
        KeyCode::Char('-') if !ctrl && arg.is_some() => {
            if let Some(arg) = arg {
                arg.sign = -arg.sign;
            }
            true
        }
        // M-<digit> starts a numeric argument; digits extend it.
        KeyCode::Char(d) if d.is_ascii_digit() && alt => {
            push_digit(arg, d);
            true
        }
        KeyCode::Char(d) if d.is_ascii_digit() && !ctrl && arg.is_some() => {
            push_digit(arg, d);
            true
        }
        _ => false,
    }
}

fn push_digit(arg: &mut Option<ArgState>, d: char) {
    let n = d.to_digit(10).unwrap_or(0);
    match arg {
        Some(arg) if arg.digits => {
            arg.magnitude = arg.magnitude.saturating_mul(10).saturating_add(n);
        }
        Some(arg) => {
            arg.magnitude = n;
            arg.digits = true;
        }
        None => {
            *arg = Some(ArgState {
                magnitude: n,
                sign: 1,
                digits: true,
            })
        }
    }
}

/// Consume the pending numeric argument, returning it (default `1`).
pub fn take(arg: &mut Option<ArgState>) -> i32 {
    arg.take().map(ArgState::value).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    #[test]
    fn ctrl_u_multiplies() {
        let mut arg = None;
        assert!(handle_key(
            &mut arg,
            key(KeyCode::Char('u'), KeyModifiers::CONTROL),
            true
        ));
        assert_eq!(
            arg,
            Some(ArgState {
                magnitude: 4,
                sign: 1,
                digits: false
            })
        );
        handle_key(
            &mut arg,
            key(KeyCode::Char('u'), KeyModifiers::CONTROL),
            true,
        );
        assert_eq!(arg.unwrap().value(), 16);
    }

    #[test]
    fn meta_digits_build_a_number() {
        let mut arg = None;
        handle_key(&mut arg, key(KeyCode::Char('3'), KeyModifiers::ALT), false);
        handle_key(&mut arg, key(KeyCode::Char('2'), KeyModifiers::NONE), false);
        assert_eq!(
            arg,
            Some(ArgState {
                magnitude: 32,
                sign: 1,
                digits: true
            })
        );
        assert_eq!(take(&mut arg), 32);
        assert_eq!(take(&mut arg), 1);
    }

    #[test]
    fn meta_minus_flips_the_sign() {
        let mut arg = None;
        handle_key(&mut arg, key(KeyCode::Char('-'), KeyModifiers::ALT), false);
        assert_eq!(arg.unwrap().value(), -1);
        handle_key(&mut arg, key(KeyCode::Char('-'), KeyModifiers::NONE), false);
        assert_eq!(arg.unwrap().value(), 1);
    }
}
