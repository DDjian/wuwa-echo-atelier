//! Desktop preferences are a projection, never a replacement of legacy rules.
use crate::Patch;
use serde::{Deserialize, Serialize};

pub fn preferences(mut stored: Patch, input: &Patch) -> Patch {
    stored.based_on = input.based_on;
    stored.star.clone_from(&input.star);
    stored.pin.clone_from(&input.pin);
    stored.target.clone_from(&input.target);
    stored.targets.clone_from(&input.targets);
    stored.branches.clone_from(&input.branches);
    stored.energy.clone_from(&input.energy);
    stored.zoom = input.zoom;
    stored.offsets = input.offsets;
    stored.updates.clone_from(&input.updates);
    stored.sources.clone_from(&input.sources);
    stored
}
pub fn effective(stored: &Patch) -> Patch {
    preferences(Patch::default(), stored)
}
pub fn legacy(p: &Patch) -> bool {
    p.only_mine
        || !p.enabled.is_empty()
        || !p.add_build.is_empty()
        || !p.hide_build.is_empty()
        || !p.block_relation.is_empty()
        || !p.build_override.is_empty()
        || !p.set_override.is_empty()
        || !p.order.is_empty()
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub code: String,
}
impl Default for Binding {
    fn default() -> Self {
        Self {
            ctrl: false,
            alt: true,
            shift: false,
            code: "KeyE".into(),
        }
    }
}
impl Binding {
    pub fn keys(&self) -> Result<(u32, u32), &'static str> {
        let mods = self.alt as u32 + 2 * self.ctrl as u32 + 4 * self.shift as u32;
        let vk = match self.code.as_bytes() {
            [b'K', b'e', b'y', c @ b'A'..=b'Z']
            | [b'D', b'i', b'g', b'i', b't', c @ b'0'..=b'9'] => *c as u32,
            [b'F', c @ b'1'..=b'9'] => 112 + (*c - b'1') as u32,
            b"F10" => 121,
            b"F11" => 122,
            _ => return Err("invalid"),
        };
        if mods == 0 {
            return Err("invalid");
        }
        if (self.alt && vk == 115)
            || (self.ctrl
                && !self.alt
                && matches!(
                    vk,
                    65 | 67 | 70 | 76 | 78 | 79 | 80 | 82 | 83 | 84 | 86 | 87 | 88 | 89 | 90 | 115
                ))
            || (self.shift && vk == 121)
        {
            return Err("reserved");
        }
        Ok((mods, vk))
    }
    pub fn label(&self) -> String {
        let mut labels = vec![];
        if self.ctrl {
            labels.push("Ctrl")
        };
        if self.alt {
            labels.push("Alt")
        };
        if self.shift {
            labels.push("Shift")
        };
        labels.push(
            self.code
                .trim_start_matches("Key")
                .trim_start_matches("Digit"),
        );
        labels.join("+")
    }
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Status {
    pub binding: Binding,
    pub state: &'static str,
    pub revision: u64,
}
pub trait Registry {
    fn register(&mut self, id: i32, key: &Binding) -> Result<(), &'static str>;
    fn release(&mut self, id: i32) -> bool;
    fn commit(&mut self, key: &Binding) -> Result<(), &'static str>;
}
pub struct PickerHotkey {
    pub status: Status,
    active: Option<i32>,
    pending: Vec<i32>,
}
impl PickerHotkey {
    pub fn new(binding: Binding) -> Self {
        Self {
            status: Status {
                binding,
                state: "inactive",
                revision: 0,
            },
            active: None,
            pending: vec![],
        }
    }
    fn release(&mut self, sys: &mut impl Registry, id: i32) {
        if !sys.release(id) {
            self.pending.push(id)
        }
    }
    pub fn foreground(&mut self, sys: &mut impl Registry, target: bool, retry: bool) {
        self.pending.retain(|id| !sys.release(*id));
        let state = if !target {
            if let Some(id) = self.active.take() {
                self.release(sys, id)
            }
            "inactive"
        } else if self.active.is_some()
            || (!retry && self.status.state != "inactive")
            || !self.pending.is_empty()
        {
            return;
        } else {
            match sys.register(42, &self.status.binding) {
                Ok(()) => {
                    self.active = Some(42);
                    "active"
                }
                Err("occupied") => "conflict",
                Err(_) => "error",
            }
        };
        if self.status.state != state {
            self.status.state = state;
            self.status.revision += 1;
        }
    }
    pub fn change(
        &mut self,
        sys: &mut impl Registry,
        binding: Binding,
        revision: u64,
    ) -> Result<(), &'static str> {
        binding.keys()?;
        if revision != self.status.revision || !self.pending.is_empty() {
            return Err("busy");
        }
        if binding == self.status.binding && self.active.is_some() {
            return Ok(());
        }
        let id = if self.active == Some(42) { 43 } else { 42 };
        sys.register(id, &binding)?;
        if let Err(err) = sys.commit(&binding) {
            self.release(sys, id);
            return Err(err);
        }
        if let Some(old) = self.active.replace(id) {
            self.release(sys, old)
        }
        self.status = Status {
            binding,
            state: "active",
            revision: revision + 1,
        };
        Ok(())
    }
    pub fn accepts(&self, id: i32, packed: u32) -> bool {
        self.active == Some(id) && self.status.binding.keys() == Ok((packed & 0xffff, packed >> 16))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn effective_patch_preserves_archive() {
        let mut stored = Patch::default();
        stored.only_mine = true;
        stored.enabled.insert(1210, false);
        stored.set_override.insert(27, false);
        stored.zoom = Some(110);
        let mut p = effective(&stored);
        assert!(!legacy(&p));
        assert_eq!(p.zoom, Some(110));
        p.pin.insert(1210, true);
        p.synced.insert(1210);
        p.enabled.insert(1210, true);
        let next = preferences(stored, &p);
        assert!(
            next.only_mine
                && next.pin[&1210]
                && !next.enabled[&1210]
                && !next.set_override[&27]
                && next.synced.is_empty()
        );
    }
    #[derive(Default)]
    struct Fake {
        fail: &'static str,
        ids: Vec<i32>,
    }
    impl Registry for Fake {
        fn register(&mut self, id: i32, _: &Binding) -> Result<(), &'static str> {
            if self.fail == "occupied" {
                return Err(self.fail);
            }
            assert!(!self.ids.contains(&id));
            self.ids.push(id);
            Ok(())
        }
        fn commit(&mut self, _: &Binding) -> Result<(), &'static str> {
            match self.fail {
                "io" | "inactive" => Err(self.fail),
                _ => Ok(()),
            }
        }
        fn release(&mut self, id: i32) -> bool {
            if self.fail == "release" {
                return false;
            }
            self.ids.retain(|i| *i != id);
            true
        }
    }
    #[test]
    fn hotkey_transaction() {
        let mut s = Fake::default();
        let mut h = PickerHotkey::new(Binding::default());
        s.fail = "occupied";
        h.foreground(&mut s, true, true);
        assert_eq!(h.status.state, "conflict");
        s.fail = "";
        h.foreground(&mut s, true, true);
        let rev = h.status.revision;
        let b = Binding {
            ctrl: true,
            alt: false,
            shift: true,
            code: "KeyQ".into(),
        };
        assert_eq!(b.label(), "Ctrl+Shift+Q");
        for fail in ["occupied", "io", "inactive"] {
            s.fail = fail;
            assert_eq!(h.change(&mut s, b.clone(), rev), Err(fail));
            assert_eq!(s.ids, [42]);
            assert!(h.accepts(42, 0x450001))
        }
        s.fail = "release";
        h.change(&mut s, b.clone(), rev).unwrap();
        assert!(h.accepts(43, 0x510006));
        assert!(!h.accepts(42, 0x450001));
        assert!(!h.accepts(43, 0x450001));
        assert_eq!(h.change(&mut s, b, rev), Err("busy"));
        s.fail = "";
        h.foreground(&mut s, false, false);
        assert!(s.ids.is_empty());
    }
    #[test]
    fn key_validation() {
        for code in ["F4", "F12", "F01", "MetaLeft", "Keyé", "Numpad0"] {
            assert!(Binding {
                code: code.into(),
                ..Default::default()
            }
            .keys()
            .is_err())
        }
        assert!(Binding {
            alt: false,
            ..Default::default()
        }
        .keys()
        .is_err());
    }
}
