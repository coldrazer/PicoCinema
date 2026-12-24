use anyhow::Result;

use log::warn;
use openxr as xr;
type Session = xr::Session<xr::Vulkan>;

struct Side {
    path: xr::Path,
}

pub struct Controls {
    sides: [Side; 2],

    select: xr::Action<bool>,
    set: xr::ActionSet,
}

impl Controls {
    pub fn new(s: &Session) -> Result<Self> {
        let x = s.instance();
        let set = x.create_action_set("cinema", "Cinema", 0)?;
        let users = ["/user/hand/right", "/user/hand/left"];
        let paths = [x.string_to_path(users[0])?, x.string_to_path(users[1])?];

        let select = set.create_action::<bool>("select", "Select", &paths)?;
        let ex = x.exts();
        for (profile, trigger, enabled) in [
            ("khr/simple_controller", "select/click", true),
            (
                "bytedance/pico4_controller",
                "trigger/value",
                ex.bd_controller_interaction.is_some(),
            ),
            (
                "bytedance/pico_neo3_controller",
                "trigger/value",
                ex.bd_controller_interaction.is_some(),
            ),
            (
                "bytedance/pico_ultra_controller_bd",
                "trigger/value",
                ex.bd_ultra_controller_interaction.is_some(),
            ),
            (
                "khr/generic_controller",
                "trigger/value",
                ex.khr_generic_controller.is_some(),
            ),
        ] {
            if !enabled {
                continue;
            }
            let mut bindings = Vec::new();
            for u in users {
                bindings.push(xr::Binding::new(
                    &select,
                    x.string_to_path(&format!("{u}/input/{trigger}"))?,
                ));
            }
            if let Err(e) = x.suggest_interaction_profile_bindings(
                x.string_to_path(&format!("/interaction_profiles/{profile}"))?,
                &bindings,
            ) {
                warn!("Binding {profile}: {e}");
            }
        }
        s.attach_action_sets(&[&set])?;

        let sides = paths.map(|path| Side { path });
        Ok(Self { sides, select, set })
    }
    pub fn pressed(&self, s: &Session) -> bool {
        s.sync_actions(&[(&self.set).into()]).is_ok()
            && self.sides.iter().any(|side| {
                self.select
                    .state(s, side.path)
                    .is_ok_and(|a| a.is_active && a.current_state)
            })
    }
}
