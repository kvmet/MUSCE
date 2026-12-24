use super::*;

impl Sessions {
    pub fn settings(&self, id: ConnectionId) -> &Settings {
        &self.map[&id].settings
    }

    pub fn belongs_to(&self, id: ConnectionId, account: AccountId) -> bool {
        self.map
            .get(&id)
            .is_some_and(|s| s.account == Some(account))
    }

    pub fn load_preferences(
        &mut self,
        id: ConnectionId,
        rows: Vec<(String, String)>,
        reply: &mut String,
    ) {
        let Some(session) = self.map.get_mut(&id) else {
            return;
        };
        session.settings.clear_saved();
        for (key, value) in rows {
            let Some(definition) = self.registry.get(&key) else {
                continue;
            };
            match definition.parse(&value) {
                Some(change) if change.value() == Some(value.as_str()) => {
                    session.settings.apply_saved(&change)
                }
                _ => {
                    tracing::warn!(?id, %key, "invalid stored preference");
                    reply.push_str(&format!(" Invalid saved setting {key}. The account default applies. Use @settings reset {key} to clear it."));
                }
            }
        }
    }

    pub fn refresh_preference(&mut self, account: AccountId, change: &Preference) {
        for session in self.map.values_mut().filter(|s| s.account == Some(account)) {
            session.settings.clear_temporary(change.key());
            session.settings.apply_saved(change);
        }
    }

    pub(super) fn settings_command(
        &mut self,
        id: ConnectionId,
        args: &[&str],
        ops: &mut Vec<AccountOp>,
        emit: &mut impl FnMut(Outgoing),
    ) {
        let Some(session) = self.map.get_mut(&id) else {
            return;
        };
        let usage = "Use @settings [key] [value] or @settings reset <key>.";
        let key = match args {
            [] => {
                let lines = self
                    .registry
                    .all()
                    .map(|d| d.describe(&session.settings))
                    .collect::<Vec<_>>();
                feedback(id, &format!("{}\n{usage}", lines.join("\n")), emit);
                return;
            }
            ["reset", key] => *key,
            [key] | [key, _] if *key != "reset" => *key,
            _ => return feedback(id, usage, emit),
        };
        let Some(definition) = self.registry.get(key) else {
            return feedback(id, "Unknown setting. Use @settings to list settings.", emit);
        };
        let change = match args {
            ["reset", _] => definition.reset(),
            [_, value] => match definition.parse(value) {
                Some(change) => change,
                None => {
                    return feedback(
                        id,
                        &format!("Invalid value for {key}. {}", definition.help),
                        emit,
                    );
                }
            },
            _ => {
                return feedback(
                    id,
                    &format!(
                        "{}\n{}",
                        definition.describe(&session.settings),
                        definition.help
                    ),
                    emit,
                );
            }
        };
        if let Some(account) = session.account {
            ops.push(AccountOp::SetPreference {
                conn: id,
                account,
                change,
            });
        } else {
            session.settings.apply_temporary(&change);
            feedback(id, &definition.describe(&session.settings), emit);
        }
    }
}
