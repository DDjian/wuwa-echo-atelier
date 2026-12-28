//! Recognition boundary. Only a confirmed detail -> training transition may transfer evidence.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Identity {
    pub window_epoch: u64,
    pub item_epoch: u64,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Context {
    pub cost: Option<u8>,
    pub set: Option<u16>,
    pub role: Option<u16>,
}
#[derive(Default)]
pub struct Transition(Option<(Identity, Context)>);
impl Transition {
    pub fn detail(&mut self, id: Identity, verified: Option<Context>) {
        self.0 = verified.map(|c| (id, c));
    }
    pub fn clear(&mut self) {
        self.0 = None
    }
    /// Caller supplies the intersection of evidence from name and main-stat level tables.
    pub fn enter_training(
        &mut self,
        id: Identity,
        from_detail: bool,
        possible_costs: &[u8],
    ) -> Context {
        let prior = self.0.take();
        if let Some((prev, c)) = prior {
            if from_detail
                && prev == id
                && c.cost.is_some_and(|v| {
                    matches!(v, 1 | 3 | 4)
                        && (possible_costs.is_empty() || possible_costs.contains(&v))
                })
            {
                return c;
            }
        }
        Context {
            cost: match possible_costs {
                [v @ (1 | 3 | 4)] => Some(*v),
                _ => None,
            },
            ..Default::default()
        }
    }
}
#[test]
fn same_card_only() {
    let mut t = Transition::default();
    let a = Identity {
        window_epoch: 1,
        item_epoch: 1,
    };
    let b = Identity { item_epoch: 2, ..a };
    let c = Context {
        cost: Some(3),
        set: Some(39),
        role: Some(1213),
    };
    t.detail(a, Some(c));
    assert_eq!(t.enter_training(a, true, &[]), c);
    t.detail(a, Some(c));
    assert_eq!(t.enter_training(b, true, &[3, 4]), Context::default());
    assert_eq!(
        t.enter_training(a, false, &[4]),
        Context {
            cost: Some(4),
            ..Default::default()
        }
    )
}
