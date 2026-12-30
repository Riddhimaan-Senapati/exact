//! The names, slots and frames that a scope gives to the script inside it.
use super::*;

impl Scope {
    /// The scope of an action that this one names. It has neither this action's event nor its arguments.
    pub(crate) fn for_another_action(&self) -> Self {
        Self {
            command_site: None,
            action: None,
            command_args: None,
            callback_event: false,
            ..self.clone()
        }
    }

    pub(crate) fn with_command_args(&self, args: exact_plan::ArgsRange) -> Self {
        Self {
            command_args: Some(args),
            ..self.clone()
        }
    }
    /// The name the next frame binds its item or match value to.
    pub fn next(&self, joined: bool) -> String {
        self.name('v', joined).js()
    }

    pub(super) fn name(&self, prefix: char, joined: bool) -> FrameName {
        let depth = if joined {
            0
        } else {
            self.visible_frames().len()
        };
        FrameName::Local(prefix, depth)
    }
    /// The scope inside a row or arm binding `value` and `index`, by name;
    /// `failure` when the value is a resource's failure record.
    pub fn with(&self, value: Option<String>, index: Option<String>, failure: bool) -> Scope {
        debug_assert_eq!(self.shift, 0);
        let mut inner = self.clone();
        inner.root_text = false;
        inner.frames.push((
            value.map(FrameName::Expression),
            index.map(FrameName::Expression),
            failure,
            None,
        ));
        inner
    }
    pub fn in_region(mut self, region: u32) -> Self {
        self.frames.last_mut().expect("a region adds a frame").3 = Some(region);
        self
    }
    pub(crate) fn owner(&self, plan: &Plan, owner: Option<exact_plan::ArmsId>) -> Checked<Self> {
        Ok(Self {
            shift: self.shift + self.owner_offset(plan, owner)?,
            timer_clock: false,
            ..self.clone()
        })
    }
    pub(crate) fn owner_offset(
        &self,
        plan: &Plan,
        owner: Option<exact_plan::ArmsId>,
    ) -> Checked<u32> {
        let frames = plan
            .owner_frames(self.visible_frames(), owner, |f| f.3)
            .ok_or("derive owner is outside its lexical scope")?;
        Ok((self.visible_frames().len() - frames.len()) as u32)
    }
    pub(crate) fn index(&self, plan: &Plan, depth: u64) -> Option<String> {
        if let Some(row) = self.frame_region(depth) {
            plan.facts.index_reads.borrow_mut().insert(row);
        }
        if self.uses_route_frames(plan) {
            Some(format!("items[{}]", self.frame_offset(plan, depth) + 1))
        } else {
            self.frame(depth)?.1.as_ref().map(FrameName::js)
        }
    }
    pub(crate) fn slot(&self, plan: &Plan, id: u32, index: usize) -> String {
        if let Some(visit) = self
            .visit
            .filter(|_| plan.slots[id as usize].owner.is_some())
        {
            format!("visitSlot({index},{visit})")
        } else if (self.instances || self.component_def.is_some()) && plan.instance_value(id) {
            if self.flat || self.component_def.is_some() {
                format!("(routeLocal({index},k).value)")
            } else {
                format!("routeLocal({index},k).value")
            }
        } else if plan.instance_value(id) {
            if let Some(capture) = &self.derive_callees {
                capture.borrow_mut().mark_route_slot(index)
            } else {
                format!("s{index}")
            }
        } else {
            format!("s{index}")
        }
    }
    pub(crate) fn shift(&self) -> u32 {
        self.shift
    }
    /// Joined routes store the innermost frame first. Every arm counts toward
    /// lexical depth, but only an arm that binds a value has a place in `items`.
    /// If any row reads its index, the slot after each value holds it.
    pub(crate) fn frame_offset(&self, plan: &Plan, depth: u64) -> usize {
        let bound = self
            .frames
            .iter()
            .rev()
            .take(self.shift as usize + depth as usize)
            .filter(|frame| frame.0.is_some())
            .count();
        bound * if indexed(plan) { 2 } else { 1 }
    }
    pub(crate) fn values(&self, plan: &Plan) -> Vec<String> {
        if !self.uses_route_frames(plan) {
            return self
                .visible_frames()
                .iter()
                .flat_map(|(value, index, ..)| value.iter().chain(index.iter()).map(FrameName::js))
                .collect();
        }
        let end = self.frame_offset(plan, self.visible_frames().len() as u64);
        (self.frame_offset(plan, 0)..end)
            .rev()
            .map(|at| format!("items[{at}]"))
            .collect()
    }
    /// A flat key receives the row separately from its parent's array.
    /// A condition takes no position in it.
    pub(crate) fn key_arguments(mut self, plan: &Plan, parent: &str) -> Self {
        let width = if indexed(plan) { 2 } else { 1 };
        self.named_frames = true;
        let outer = self.frames.iter_mut().rev().skip(1);
        for (i, (value, index, ..)) in outer.filter(|frame| frame.0.is_some()).enumerate() {
            *value = Some(FrameName::Expression(format!("{parent}[{}]", i * width)));
            if let Some(name) = index {
                *name = FrameName::Expression(format!("{parent}[{}]", i * width + 1));
            }
        }
        self
    }
    /// Component factories, flat keys and proof scans bind row arguments by name.
    pub(crate) fn uses_route_frames(&self, plan: &Plan) -> bool {
        !self.named_frames && self.component_def.is_none() && crate::routes::joined(plan)
    }
    pub(super) fn visible_frames(&self) -> &[Frame] {
        &self.frames[..self.frames.len() - self.shift as usize]
    }
    pub(super) fn frame(&self, depth: u64) -> Option<&Frame> {
        self.visible_frames().iter().rev().nth(depth as usize)
    }
}

#[test]
fn row_names_count_empty_frames_and_keep_parent_key_lookups_local() {
    let compiled = contract::compile(
        "component App:
  view:
    column:
      for a in [1] key=a:
        if a > 0:
          for b, i in [2] key=b:
            text `${a} ${b} ${i}`
",
    )
    .unwrap();
    for joined in [false, true] {
        let plan = Plan::new(&compiled);
        plan.facts.joined.set(joined).unwrap();
        let arm = plan.regions[2].arms.iter().next().unwrap();
        let scope = Scope::at_arm(&plan, arm);
        let key = scope.clone().key_arguments(&plan, "parent");
        let (item, index) = if joined { ("v", "x") } else { ("v2", "x2") };
        assert_eq!(key.values(&plan), ["parent[0]", "parent[1]", item, index]);
        assert_eq!(
            scope.item(&plan, 2).unwrap(),
            if joined { "items[2]" } else { "v" }
        );
    }
}
