//! Refuerzo de atajos en KDE Plasma (KGlobalAccel).
//!
//! En Wayland el portal `GlobalShortcuts` de KDE puede aceptar el
//! `shortcut_id` en `BindShortcuts` y dejar la acción sin teclas activas: el
//! portal devuelve `trigger_description` vacío, pero Rune solo comprueba que
//! el ID aparezca en la respuesta y no expone el estado real. Este módulo
//! lee el estado en KGlobalAccel por D-Bus y, solo si la acción pertenece al
//! componente de Capturador y está vacía, asigna la combinación preferida.
//!
//! Nunca escribe `kglobalshortcutsrc` a mano: KGlobalAccel persiste el cambio.
//! Si KGlobalAccel no está disponible, la sesión no es KDE o la combinación
//! está ocupada por otro componente, no se toca nada y se registra el motivo.

use std::future::Future;
use std::time::Duration;

const KDE_SERVICE: &str = "org.kde.kglobalaccel";
const KDE_PATH: &str = "/kglobalaccel";
const KDE_INTERFACE: &str = "org.kde.KGlobalAccel";
const KDE_COMPONENT_INTERFACE: &str = "org.kde.kglobalaccel.Component";
const CAPTURADOR_FRIENDLY: &str = "Capturador";
/// `KGlobalAccel::SetPresent` en KGlobalAccel 6.32 (`src/kglobalaccel_p.h`):
/// marca la tecla como activa sin tocar el atajo por defecto.
const SET_PRESENT: u32 = 2;

const MOD_SHIFT: i32 = 0x0200_0000;
const MOD_CTRL: i32 = 0x0400_0000;
const MOD_ALT: i32 = 0x0800_0000;
const MOD_META: i32 = 0x1000_0000;

/// Petición de un atajo ya aceptado por el portal, listo para verificar en KDE.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KdeShortcutRequest {
    /// Índice de la ranura en la UI; `usize::MAX` para el alternativo.
    pub slot: usize,
    pub action_id: &'static str,
    pub description: &'static str,
    /// Atajo canónico que entiende Rune/Capturador (p. ej. `ctrl+printscreen`).
    pub chord: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum KdeShortcutState {
    /// La acción ya tenía una tecla activa (propia o personalizada por el
    /// usuario): no se toca.
    Active,
    /// Estaba vacía y KGlobalAccel activó la combinación preferida.
    Reinforced,
    /// KDE está presente, pero la acción sigue sin tecla activa.
    NotActive(String),
    /// No se pudo comprobar (KGlobalAccel ausente u otro motivo no concluyente).
    Unchecked(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KdeShortcutOutcome {
    pub slot: usize,
    pub state: KdeShortcutState,
}

/// Decide si una sesión de escritorio es KDE/Plasma a partir de sus variables.
pub(crate) fn current_desktop_is_kde(current: Option<&str>, session: Option<&str>) -> bool {
    [current, session].into_iter().flatten().any(|value| {
        value.split(':').any(|part| {
            part.trim().eq_ignore_ascii_case("KDE") || part.trim().eq_ignore_ascii_case("Plasma")
        })
    })
}

pub(crate) fn is_kde_session() -> bool {
    let current = std::env::var("XDG_CURRENT_DESKTOP").ok();
    let session = std::env::var("XDG_SESSION_DESKTOP").ok();
    current_desktop_is_kde(current.as_deref(), session.as_deref())
}

/// Traduce un atajo canónico de Capturador a un entero de `QKeySequence` de Qt,
/// que es lo que espera KGlobalAccel por D-Bus.
pub(crate) fn qt_key_sequence(chord: &str) -> Option<i32> {
    let trimmed = chord.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut modifiers = 0i32;
    let mut key = None;
    for raw in trimmed.split('+') {
        let part = raw.trim().to_ascii_lowercase();
        match part.as_str() {
            "" => return None,
            "ctrl" | "control" => modifiers |= MOD_CTRL,
            "alt" => modifiers |= MOD_ALT,
            "shift" | "mayús" | "mayus" => modifiers |= MOD_SHIFT,
            "super" | "meta" | "win" | "windows" => modifiers |= MOD_META,
            _ => {
                if key.is_some() {
                    return None;
                }
                key = Some(qt_key(&part)?);
            }
        }
    }
    Some(modifiers | key?)
}

fn qt_key(name: &str) -> Option<i32> {
    if name.chars().count() == 1 {
        let byte = name.as_bytes()[0];
        if byte.is_ascii_alphanumeric() || b",./;'[]\\-=".contains(&byte) {
            return Some(byte.to_ascii_uppercase() as i32);
        }
    }
    let key = match name {
        "printscreen" | "print" | "prtsc" => 0x0100_0009,
        "escape" => 0x0100_0000,
        "tab" => 0x0100_0001,
        "backspace" => 0x0100_0003,
        "enter" | "return" => 0x0100_0004,
        "insert" => 0x0100_0006,
        "delete" => 0x0100_0007,
        "pause" => 0x0100_0008,
        "home" => 0x0100_0010,
        "end" => 0x0100_0011,
        "left" => 0x0100_0012,
        "up" => 0x0100_0013,
        "right" => 0x0100_0014,
        "down" => 0x0100_0015,
        "pageup" => 0x0100_0016,
        "pagedown" => 0x0100_0017,
        "capslock" => 0x0100_0024,
        "numlock" => 0x0100_0025,
        "scrolllock" => 0x0100_0026,
        "space" => 0x20,
        "menu" => 0x0100_0055,
        _ => {
            let number = name.strip_prefix('f')?.parse::<u8>().ok()?;
            if !(1..=24).contains(&number) {
                return None;
            }
            0x0100_0030 + i32::from(number - 1)
        }
    };
    Some(key)
}

#[derive(Debug, PartialEq, Eq)]
enum ActionPlan {
    AlreadyActive,
    Assign,
    Conflict,
    Unsupported,
}

fn plan_action(
    active: &[i32],
    desired: Option<i32>,
    available: bool,
    owners: &[String],
    component: &str,
) -> ActionPlan {
    if !active.is_empty() {
        return ActionPlan::AlreadyActive;
    }
    if desired.is_none() {
        return ActionPlan::Unsupported;
    }
    if available {
        return ActionPlan::Assign;
    }
    if !owners.is_empty() && owners.iter().all(|owner| owner == component) {
        return ActionPlan::Assign;
    }
    ActionPlan::Conflict
}

async fn timed<T>(seconds: u64, future: impl Future<Output = T>) -> Result<T, String> {
    futures_lite::future::or(async { Ok(future.await) }, async {
        async_io::Timer::after(Duration::from_secs(seconds)).await;
        Err("tiempo de espera agotado".to_string())
    })
    .await
}

fn all_unchecked(requests: &[KdeShortcutRequest], reason: &str) -> Vec<KdeShortcutOutcome> {
    requests
        .iter()
        .map(|request| KdeShortcutOutcome {
            slot: request.slot,
            state: KdeShortcutState::Unchecked(reason.to_string()),
        })
        .collect()
}

fn is_no_such_component(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::MethodError(name, _, _) => name.as_str().ends_with("NoSuchComponent"),
        _ => error.to_string().contains("NoSuchComponent"),
    }
}

async fn run_inner(
    component: &str,
    requests: &[KdeShortcutRequest],
) -> Result<Vec<KdeShortcutOutcome>, String> {
    let connection = timed(2, zbus::Connection::session())
        .await?
        .map_err(|error| format!("sin bus de sesión: {error}"))?;
    let proxy = zbus::Proxy::new(&connection, KDE_SERVICE, KDE_PATH, KDE_INTERFACE)
        .await
        .map_err(|error| error.to_string())?;
    let component_path: zbus::zvariant::OwnedObjectPath =
        match timed(2, proxy.call("getComponent", &(component,))).await? {
            Ok(path) => path,
            Err(error) if is_no_such_component(&error) => {
                return Ok(all_unchecked(
                    requests,
                    "KGlobalAccel no tiene el componente de Capturador",
                ));
            }
            Err(error) => return Err(format!("getComponent: {error}")),
        };
    let component_proxy = zbus::Proxy::new(
        &connection,
        KDE_SERVICE,
        component_path.as_str().to_owned(),
        KDE_COMPONENT_INTERFACE,
    )
    .await
    .map_err(|error| error.to_string())?;
    let unique_name: String = timed(2, component_proxy.get_property("uniqueName"))
        .await?
        .map_err(|error| format!("uniqueName: {error}"))?;
    if unique_name != component {
        return Ok(all_unchecked(
            requests,
            "el componente KDE no corresponde a Capturador",
        ));
    }
    let names: Vec<String> = timed(2, component_proxy.call("shortcutNames", &()))
        .await?
        .map_err(|error| format!("shortcutNames: {error}"))?;
    let mut outcomes = Vec::with_capacity(requests.len());
    for request in requests {
        let desired = qt_key_sequence(&request.chord);
        if !names.iter().any(|name| name == request.action_id) {
            let reason = format!(
                "KDE no tiene registrada la acción «{}» en KGlobalAccel.",
                request.action_id
            );
            eprintln!("capturador: atajo KDE «{}»: {reason}", request.chord);
            outcomes.push(KdeShortcutOutcome {
                slot: request.slot,
                state: KdeShortcutState::NotActive(reason),
            });
            continue;
        }
        let action_id = vec![
            component.to_string(),
            request.action_id.to_string(),
            CAPTURADOR_FRIENDLY.to_string(),
            request.description.to_string(),
        ];
        let active: Vec<i32> = timed(2, proxy.call("shortcut", &(action_id.clone(),)))
            .await?
            .map_err(|error| format!("shortcut: {error}"))?;
        let mut available = false;
        let mut owners = Vec::new();
        if active.is_empty() {
            if let Some(key) = desired {
                available = timed(
                    2,
                    proxy.call("isGlobalShortcutAvailable", &(key, component.to_string())),
                )
                .await?
                .map_err(|error| format!("isGlobalShortcutAvailable: {error}"))?;
                if !available {
                    let rows: Vec<(
                        String,
                        String,
                        String,
                        String,
                        String,
                        String,
                        Vec<i32>,
                        Vec<i32>,
                    )> = timed(2, proxy.call("getGlobalShortcutsByKey", &(key,)))
                        .await?
                        .map_err(|error| format!("getGlobalShortcutsByKey: {error}"))?;
                    owners = rows.into_iter().map(|row| row.2).collect();
                }
            }
        }
        match plan_action(&active, desired, available, &owners, component) {
            ActionPlan::AlreadyActive => outcomes.push(KdeShortcutOutcome {
                slot: request.slot,
                state: KdeShortcutState::Active,
            }),
            ActionPlan::Unsupported => {
                let reason = format!(
                    "la combinación «{}» no se puede traducir a una tecla de KDE.",
                    request.chord
                );
                eprintln!("capturador: atajo KDE: {reason}");
                outcomes.push(KdeShortcutOutcome {
                    slot: request.slot,
                    state: KdeShortcutState::Unchecked(reason),
                });
            }
            ActionPlan::Conflict => {
                let reason = format!(
                    "la combinación «{}» ya está ocupada por otra aplicación en KDE.",
                    request.chord
                );
                eprintln!("capturador: atajo KDE «{}»: {reason}", request.chord);
                outcomes.push(KdeShortcutOutcome {
                    slot: request.slot,
                    state: KdeShortcutState::NotActive(reason),
                });
            }
            ActionPlan::Assign => {
                let key = desired.expect("Assign exige una tecla");
                let returned: Vec<i32> = timed(
                    2,
                    proxy.call("setShortcut", &(action_id.clone(), vec![key], SET_PRESENT)),
                )
                .await?
                .map_err(|error| format!("setShortcut: {error}"))?;
                let readback: Vec<i32> = timed(2, proxy.call("shortcut", &(action_id,)))
                    .await?
                    .map_err(|error| format!("shortcut (relectura): {error}"))?;
                if returned.iter().any(|value| *value == key)
                    && readback.iter().any(|value| *value == key)
                {
                    outcomes.push(KdeShortcutOutcome {
                        slot: request.slot,
                        state: KdeShortcutState::Reinforced,
                    });
                } else {
                    let reason = format!(
                        "KGlobalAccel no activó «{}» (quedó sin tecla).",
                        request.chord
                    );
                    eprintln!("capturador: atajo KDE «{}»: {reason}", request.chord);
                    outcomes.push(KdeShortcutOutcome {
                        slot: request.slot,
                        state: KdeShortcutState::NotActive(reason),
                    });
                }
            }
        }
    }
    Ok(outcomes)
}

/// Refuerza en KDE los atajos que el portal aceptó pero dejó vacíos.
///
/// No debe llamarse desde el hilo de UI: hace llamadas D-Bus bloqueantes
/// acotadas a 2 s cada una. Si algo falla devuelve `Unchecked`/registra el
/// motivo y nunca entra en pánico.
pub(crate) fn reinforce_shortcuts(requests: &[KdeShortcutRequest]) -> Vec<KdeShortcutOutcome> {
    if requests.is_empty() {
        return Vec::new();
    }
    if !is_kde_session() {
        return all_unchecked(requests, "no es una sesión KDE");
    }
    let component = crate::platform::APP_ID;
    match futures_lite::future::block_on(timed(5, run_inner(component, requests))) {
        Ok(Ok(outcomes)) => outcomes,
        Ok(Err(error)) => {
            eprintln!("capturador: refuerzo de atajos KDE omitido: {error}");
            all_unchecked(requests, &error)
        }
        Err(error) => {
            eprintln!("capturador: refuerzo de atajos KDE omitido: {error}");
            all_unchecked(requests, &error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qt_sequences_match_kde_values_observed_in_kglobalaccel() {
        assert_eq!(qt_key_sequence("printscreen"), Some(16_777_225));
        assert_eq!(qt_key_sequence("ctrl+printscreen"), Some(83_886_089));
        assert_eq!(qt_key_sequence("ctrl+shift+printscreen"), Some(117_440_521));
        assert_eq!(qt_key_sequence("ctrl+shift+s"), Some(100_663_379));
        assert_eq!(qt_key_sequence("ctrl+alt+c"), Some(201_326_659));
        assert_eq!(qt_key_sequence("ctrl+alt+x"), Some(201_326_680));
        assert_eq!(qt_key_sequence("ctrl+f11"), Some(0x0400_0000 | 0x0100_003a));
        assert_eq!(qt_key_sequence(""), None);
        assert_eq!(qt_key_sequence("ctrl+desconocida"), None);
        assert_eq!(qt_key_sequence("a+b"), None);
    }

    #[test]
    fn kde_detection_accepts_kde_and_plasma_tokens_case_insensitively() {
        assert!(current_desktop_is_kde(Some("KDE"), None));
        assert!(current_desktop_is_kde(Some("KDE:Plasma"), None));
        assert!(current_desktop_is_kde(None, Some("plasma")));
        assert!(!current_desktop_is_kde(Some("GNOME"), Some("gnome")));
        assert!(!current_desktop_is_kde(None, None));
    }

    #[test]
    fn plan_never_overwrites_an_active_or_customized_action() {
        let key = 16_777_225;
        assert_eq!(
            plan_action(&[key], Some(key), true, &[], "com.capturador.Capturador"),
            ActionPlan::AlreadyActive
        );
        assert_eq!(
            plan_action(&[123], Some(key), true, &[], "com.capturador.Capturador"),
            ActionPlan::AlreadyActive
        );
    }

    #[test]
    fn plan_only_assigns_empty_actions_with_a_free_or_own_key() {
        let key = 83_886_089;
        let component = "com.capturador.Capturador";
        assert_eq!(
            plan_action(&[], Some(key), true, &[], component),
            ActionPlan::Assign
        );
        assert_eq!(
            plan_action(&[], Some(key), false, &[component.to_string()], component),
            ActionPlan::Assign
        );
        assert_eq!(
            plan_action(
                &[],
                Some(key),
                false,
                &["openai.Codex".to_string()],
                component
            ),
            ActionPlan::Conflict
        );
        assert_eq!(
            plan_action(&[], Some(key), false, &[], component),
            ActionPlan::Conflict
        );
        assert_eq!(
            plan_action(&[], None, true, &[], component),
            ActionPlan::Unsupported
        );
    }
}

#[cfg(test)]
mod manual_kde_tests {
    use super::*;
    use zbus::zvariant::OwnedObjectPath;

    async fn register(proxy: &zbus::Proxy<'_>, component: &str, id: &str, desc: &str) {
        let action = vec![
            component.to_string(),
            id.to_string(),
            CAPTURADOR_FRIENDLY.to_string(),
            desc.to_string(),
        ];
        proxy
            .call::<_, _, ()>("doRegister", &(action,))
            .await
            .expect("doRegister");
    }

    async fn unregister(proxy: &zbus::Proxy<'_>, component: &str, id: &str, desc: &str) {
        let action = vec![
            component.to_string(),
            id.to_string(),
            CAPTURADOR_FRIENDLY.to_string(),
            desc.to_string(),
        ];
        let _ = proxy.call::<_, _, ()>("unRegister", &(action,)).await.ok();
    }

    async fn read_key(proxy: &zbus::Proxy<'_>, component: &str, id: &str, desc: &str) -> Vec<i32> {
        let action = vec![
            component.to_string(),
            id.to_string(),
            CAPTURADOR_FRIENDLY.to_string(),
            desc.to_string(),
        ];
        proxy
            .call::<_, _, Vec<i32>>("shortcut", &(action,))
            .await
            .expect("shortcut")
    }

    /// Prueba manual contra KGlobalAccel real (KDE Plasma). Escribe acciones
    /// temporales en el bus de sesión y las borra al terminar.
    #[test]
    #[ignore = "manual: escribe en KGlobalAccel; exige CAPTURADOR_ALLOW_KDE_KGLOBALACCEL_TEST=1"]
    fn manual_kde_reinforcement_roundtrip() {
        if std::env::var_os("CAPTURADOR_ALLOW_KDE_KGLOBALACCEL_TEST").is_none() {
            panic!("define CAPTURADOR_ALLOW_KDE_KGLOBALACCEL_TEST=1 para escribir en KGlobalAccel");
        }
        futures_lite::future::block_on(async {
            let conn = zbus::Connection::session().await.expect("session bus");
            let proxy = zbus::Proxy::new(&conn, KDE_SERVICE, KDE_PATH, KDE_INTERFACE)
                .await
                .expect("proxy");
            let component = "capturador-kde-manual-test";
            let other = "capturador-kde-manual-other";
            let items = [
                ("manual-print", "Print Test"),
                ("manual-ctrl-print", "Ctrl Print Test"),
                ("manual-custom", "Custom Test"),
                ("manual-conflict", "Conflict Test"),
            ];
            for (id, desc) in items {
                register(&proxy, component, id, desc).await;
            }
            register(&proxy, other, "manual-taken", "Taken Test").await;
            let custom_key = qt_key_sequence("ctrl+alt+f21").unwrap();
            let taken_key = qt_key_sequence("ctrl+alt+f23").unwrap();
            let custom_action = vec![
                component.to_string(),
                "manual-custom".to_string(),
                CAPTURADOR_FRIENDLY.to_string(),
                "Custom Test".to_string(),
            ];
            let _: Vec<i32> = proxy
                .call(
                    "setShortcut",
                    &(custom_action, vec![custom_key], SET_PRESENT),
                )
                .await
                .expect("set custom");
            let taken_action = vec![
                other.to_string(),
                "manual-taken".to_string(),
                CAPTURADOR_FRIENDLY.to_string(),
                "Taken Test".to_string(),
            ];
            let _: Vec<i32> = proxy
                .call("setShortcut", &(taken_action, vec![taken_key], SET_PRESENT))
                .await
                .expect("set taken");

            let requests = vec![
                KdeShortcutRequest {
                    slot: 0,
                    action_id: "manual-print",
                    description: "Print Test",
                    chord: "ctrl+alt+f19".into(),
                },
                KdeShortcutRequest {
                    slot: 1,
                    action_id: "manual-ctrl-print",
                    description: "Ctrl Print Test",
                    chord: "ctrl+alt+f20".into(),
                },
                KdeShortcutRequest {
                    slot: 2,
                    action_id: "manual-custom",
                    description: "Custom Test",
                    chord: "ctrl+alt+f22".into(),
                },
                KdeShortcutRequest {
                    slot: 3,
                    action_id: "manual-conflict",
                    description: "Conflict Test",
                    chord: "ctrl+alt+f23".into(),
                },
            ];
            let outcomes = run_inner(component, &requests).await.expect("run_inner");

            let state = |slot: usize| {
                outcomes
                    .iter()
                    .find(|outcome| outcome.slot == slot)
                    .map(|outcome| &outcome.state)
                    .expect("outcome for slot")
            };
            assert_eq!(state(0), &KdeShortcutState::Reinforced);
            assert_eq!(state(1), &KdeShortcutState::Reinforced);
            assert_eq!(state(2), &KdeShortcutState::Active);
            assert!(matches!(state(3), KdeShortcutState::NotActive(_)));

            assert_eq!(
                read_key(&proxy, component, "manual-print", "Print Test").await,
                vec![qt_key_sequence("ctrl+alt+f19").unwrap()]
            );
            assert_eq!(
                read_key(&proxy, component, "manual-ctrl-print", "Ctrl Print Test").await,
                vec![qt_key_sequence("ctrl+alt+f20").unwrap()]
            );
            assert_eq!(
                read_key(&proxy, component, "manual-custom", "Custom Test").await,
                vec![custom_key]
            );
            assert!(
                read_key(&proxy, component, "manual-conflict", "Conflict Test")
                    .await
                    .is_empty()
            );

            for (id, desc) in items {
                unregister(&proxy, component, id, desc).await;
            }
            unregister(&proxy, other, "manual-taken", "Taken Test").await;
            let _: Result<OwnedObjectPath, _> = proxy.call("getComponent", &(component,)).await;
        });
    }
}
