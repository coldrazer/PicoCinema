use anyhow::Result;

use log::warn;
use openxr as xr;
type Session = xr::Session<xr::Vulkan>;

struct Side {
    path: xr::Path,
    space: xr::Space,
    down: bool,
}

pub struct Controls {
    sides: [Side; 2],

    aim: xr::Action<xr::Posef>,
    select: xr::Action<bool>,
    set: xr::ActionSet,
}

impl Controls {
    pub fn new(s: &Session) -> Result<Self> {
        let x = s.instance();
        let set = x.create_action_set("cinema", "Cinema", 0)?;
        let users = ["/user/hand/right", "/user/hand/left"];
        let paths = [x.string_to_path(users[0])?, x.string_to_path(users[1])?];

        let aim = set.create_action::<xr::Posef>("aim", "Aim", &paths)?;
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
                    &aim,
                    x.string_to_path(&format!("{u}/input/aim/pose"))?,
                ));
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

        let side = |path| -> Result<Side> {
            Ok(Side {
                path,
                space: aim.create_space(s, path, xr::Posef::IDENTITY)?,
                down: false,
            })
        };
        Ok(Self {
            sides: [side(paths[0])?, side(paths[1])?],
            select,
            aim,
            set,
        })
    }
    pub fn poll(
        &mut self,
        s: &Session,
        world: &xr::Space,
        time: xr::Time,
        head: xr::Posef,
        web: bool,
    ) -> [(Option<[f32; 2]>, bool); 2] {
        if s.sync_actions(&[(&self.set).into()]).is_err() {
            return [(None, false); 2];
        }
        self.sides
            .each_mut()
            .map(|side| {
                let pressed = self
                    .select
                    .state(s, side.path)
                    .is_ok_and(|a| a.is_active && a.current_state);
                let clicked = pressed && !side.down;
                side.down = pressed;
                let valid = xr::SpaceLocationFlags::POSITION_VALID
                    | xr::SpaceLocationFlags::ORIENTATION_VALID;
                let pose = if self.aim.is_active(s, side.path).unwrap_or(false) {
                    side.space
                        .locate(world, time)
                        .ok()
                        .filter(|p| p.location_flags.contains(valid))
                        .map(|p| p.pose)
                } else {
                    None
                };
                let hit = pose.and_then(|p| crate::panel::point(p, web));
                // Web ray coordinates can reveal keyboard input.
                if clicked && !web {
                    log::info!("Trigger aim={hit:?}");
                }
                (hit, clicked)
            })
            .map(|(hit, click)| {
                (
                    hit.or_else(|| {
                        if click {
                            crate::panel::point(head, web)
                        } else {
                            None
                        }
                    }),
                    click,
                )
            })
    }
}
