//! The messages a client and the server exchange ([`ClientMsg`], [`ServerMsg`])
//! and their payloads. The WebSocket transport (`musce_net::ws`) sends them as
//! JSON, so their serde shapes are a contract the front end binds to, generated
//! to TypeScript with `ts-rs`. A line transport uses only `ClientMsg::Line` and
//! `ServerMsg::Event`.
//!
//! See `docs/architecture/networking-and-sessions.md`.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::EventKind;

/// An entity id on the wire. It serializes as a decimal string, never a JSON
/// number: a JSON number is an IEEE double, so a browser's `JSON.parse` would
/// lose the high bits of a u64. This type is the one codec for that string, so a
/// malformed id fails when the message is parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export, type = "string"))]
pub struct WireId(pub u64);

impl Serialize for WireId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for WireId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
        // `u64::from_str` accepts a leading `+` and leading zeros; one id has one
        // spelling, so the client can compare ids as strings.
        let canonical = !text.is_empty()
            && text.bytes().all(|byte| byte.is_ascii_digit())
            && (text.len() == 1 || !text.starts_with('0'));
        if !canonical {
            return Err(serde::de::Error::custom(
                "entity id must be canonical decimal digits",
            ));
        }
        text.parse().map(WireId).map_err(serde::de::Error::custom)
    }
}

/// A message from a client. Lifecycle (`Connected`/`Disconnected`) is
/// transport-generated, never sent by a client, so it is absent here.
#[derive(Clone, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    /// A text command, exactly what a telnet client would type.
    Line { line: String },
    /// A lookup: pure, no world mutation, no narration.
    Lookup(Lookup),
    /// Perform an app-defined affordance with typed, named input bindings.
    Perform(Perform),
    /// Submit credentials through a private typed input path.
    Credentials(CredentialOp),
}

impl fmt::Debug for ClientMsg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Line { .. } => f.debug_struct("Line").field("line", &"[TEXT]").finish(),
            Self::Lookup(lookup) => f.debug_tuple("Lookup").field(lookup).finish(),
            Self::Perform(perform) => f.debug_tuple("Perform").field(perform).finish(),
            Self::Credentials(request) => f.debug_tuple("Credentials").field(request).finish(),
        }
    }
}

/// A secret carried by a typed credential operation. Its diagnostic form never
/// reveals the value.
#[derive(Clone, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export, type = "string"))]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(self) -> String {
        self.0
    }

    pub fn len_bytes(&self) -> usize {
        self.0.len()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// A credential operation initiated through a typed private input path.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum CredentialOp {
    Login {
        username: String,
        password: Secret,
    },
    ChangePassword {
        current_password: Secret,
        new_password: Secret,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum CredentialKind {
    Login,
    ChangePassword,
}

/// The typed result of one credential operation. It carries no reusable secret.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CredentialReply {
    pub operation: CredentialKind,
    pub accepted: bool,
    pub message: String,
}

/// A client message that performs one complete canonical action. Bindings name
/// app-defined input parameters; there are no engine-defined roles or fixed
/// arity. Actor identity comes from the authenticated session and results are
/// server-produced only.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Perform {
    pub affordance: String,
    pub inputs: Vec<ParameterBinding>,
}

/// A read the client asks of the world, answered by a [`ServerMsg`]; it never
/// mutates. Performing an offered action is a command, not a lookup.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "q", rename_all = "snake_case")]
pub enum Lookup {
    /// The perceivable containment tree for the actor (its room and, nested, what
    /// it holds).
    Snapshot,
    /// The affordances available on the clicked entity ("what can I do to this?").
    Offers { clicked: WireId },
}

/// A message to a client: a streamed event or the answer to a typed message,
/// tagged so the client can route it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMsg {
    /// Streamed narration/feedback, the same content the text pipe renders.
    Event {
        kind: EventKind,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[cfg_attr(feature = "ts", ts(optional))]
        node: Option<crate::RenderNode>,
    },
    /// The reply to [`Lookup::Snapshot`].
    Snapshot(SnapshotData),
    /// The reply to [`Lookup::Offers`].
    Offers { clicked: WireId, offers: Vec<Offer> },
    /// Typed results from a successfully committed [`Perform`] message.
    Performed(Performed),
    /// Result of a private typed credential operation.
    Credentials(CredentialReply),
}

/// One node of the containment tree: a projection of the world's containment
/// relation plus the app's name and kinds for the entity, never new state.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Entity {
    pub id: WireId,
    pub name: String,
    /// App kind tags (e.g. "container", "item", "exit", "locked").
    pub kinds: Vec<String>,
    /// Ids directly contained by this entity.
    pub contents: Vec<WireId>,
    /// App-projected passive detail as ordered `(label, value)` pairs (e.g. a
    /// `("description", ...)`). Opaque to the wire: the app decides what an actor
    /// perceives by presence and the client just paints the pairs. This is the
    /// same prose a narrated `examine` reveals, delivered silently as part of the
    /// read, so the pointing client renders a focused entity without a round-trip.
    pub details: Vec<(String, String)>,
}

/// The snapshot reply payload: the tree root (the actor's room), the actor, and
/// every perceivable entity. `entities[actor].contents` is the actor's inventory,
/// so it needs no separate lookup.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SnapshotData {
    pub root: WireId,
    pub actor: WireId,
    pub entities: Vec<Entity>,
}

/// One app-exposed partial canonical action and its engine classification.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Offer {
    pub affordance: String,
    pub display_name: String,
    pub parameters: Vec<ParameterDecl>,
    pub bindings: Vec<ParameterBinding>,
    pub candidates: Vec<InputCandidates>,
    pub status: OfferStatus,
}

/// Current classification of an app-exposed partial action.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OfferStatus {
    Available,
    Refused { reason: String },
    Needs { parameters: Vec<String> },
}

/// Canonical parameter mode. The client may bind inputs only; results are shown
/// in signatures and returned by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum ParameterMode {
    Input,
    Result,
}

/// Canonical value sort in a wire-safe representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ParameterSort {
    Entity,
    Text,
    Symbol { domain: String },
}

/// One app-defined parameter declaration carried in an offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ParameterDecl {
    pub id: String,
    pub label: String,
    pub sort: ParameterSort,
    pub mode: ParameterMode,
}

/// One typed canonical value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AffordanceValue {
    Entity { id: WireId },
    Text { text: String },
    Symbol { domain: String, value: String },
}

/// A value bound to one stable app-defined parameter id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ParameterBinding {
    pub parameter: String,
    pub value: AffordanceValue,
}

/// App-selected presentation candidates for one missing input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct InputCandidates {
    pub parameter: String,
    pub values: Vec<AffordanceValue>,
}

/// Successful typed results from one committed affordance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Performed {
    pub affordance: String,
    pub results: Vec<ParameterBinding>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_keep_the_text_contract_and_only_add_public_nodes() {
        use crate::{ConnectionId, Outgoing, Output, RenderNode::*};
        use serde_json::json;
        let Output::Server(plain) =
            Outgoing::event(ConnectionId(1), EventKind::Feedback, "OK").output
        else {
            panic!()
        };
        assert_eq!(
            serde_json::to_value(plain).unwrap(),
            json!({"t":"event", "kind":"feedback", "text":"OK"})
        );

        let node = Paragraphs(vec![
            Lines(vec![Heading("Hall".into()), Text("A room.".into())]),
            Inline(vec![
                Mention("Red".into()),
                Text(" sees ".into()),
                List {
                    items: vec!["a key".into(), "a book".into()],
                    last_separator: " and ",
                },
            ]),
        ]);
        let event = ServerMsg::Event {
            kind: EventKind::Narration,
            text: node.text().unwrap(),
            node: Some(node),
        };
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            json!({
                "t":"event", "kind":"narration", "text":"Hall\nA room.\n\nRed sees a key and a book",
                "node":{"kind":"paragraphs","value":[
                    {"kind":"lines","value":[{"kind":"heading","value":"Hall"},{"kind":"text","value":"A room."}]},
                    {"kind":"inline","value":[{"kind":"mention","value":"Red"},{"kind":"text","value":" sees "},
                        {"kind":"list","value":{"items":["a key","a book"],"last_separator":" and "}}]}
                ]}
            })
        );
    }

    #[test]
    fn wire_id_is_a_lossless_decimal_string() {
        let json = serde_json::to_string(&WireId(u64::MAX)).unwrap();
        assert_eq!(json, r#""18446744073709551615""#);
        assert_eq!(
            serde_json::from_str::<WireId>(&json).unwrap(),
            WireId(u64::MAX)
        );
    }

    #[test]
    fn wire_id_rejects_every_non_canonical_form() {
        for json in [
            "42",
            r#""""#,
            r#""+42""#,
            r#""042""#,
            r#""-1""#,
            r#"" 42""#,
            r#""4.2""#,
            r#""0x2a""#,
            r#""18446744073709551616""#,
        ] {
            assert!(serde_json::from_str::<WireId>(json).is_err(), "{json}");
        }
        assert!(
            serde_json::from_str::<ClientMsg>(r#"{"t":"lookup","q":"offers","clicked":"x"}"#)
                .is_err()
        );
    }

    /// The serde-compat translation of the risky enums is pinned to the shape the
    /// hand-written client bound to. ts-rs renders an internally-tagged newtype
    /// variant as a `{tag} & Inner` intersection, which is structurally the wire
    /// object (`{"t":"lookup","q":"snapshot"}`); this asserts that form survives a
    /// ts-rs bump or a serde-attr change, since a silent shift there would mistype
    /// the client with no compile error on the Rust side. `decl()` returns the
    /// declaration without writing to disk, so this needs no export dir.
    #[cfg(feature = "ts")]
    #[test]
    fn generated_enum_shapes_are_pinned() {
        use ts_rs::{Config, TS};

        let cfg = Config::default();

        let client = ClientMsg::decl(&cfg);
        assert!(client.contains(r#""t": "line""#), "{client}");
        assert!(client.contains(r#""t": "lookup" } & Lookup"#), "{client}");
        assert!(client.contains(r#""t": "perform" } & Perform"#), "{client}");
        assert!(
            client.contains(r#""t": "credentials" } & CredentialOp"#),
            "{client}"
        );

        let server = ServerMsg::decl(&cfg);
        assert!(server.contains(r#""t": "event""#), "{server}");
        assert!(
            server.contains(r#""t": "snapshot" } & SnapshotData"#),
            "{server}"
        );
        assert!(server.contains(r#""t": "offers""#), "{server}");
        assert!(server.contains(r#""t": "performed""#), "{server}");
        assert!(
            server.contains(r#""t": "credentials" } & CredentialReply"#),
            "{server}"
        );

        let status = OfferStatus::decl(&cfg);
        assert!(status.contains(r#""kind": "available""#), "{status}");
        assert!(status.contains(r#""kind": "refused""#), "{status}");
        assert!(status.contains(r#""kind": "needs""#), "{status}");

        // ts-rs would map a bare u64 to `bigint`; a `WireId` must export as `string`.
        assert!(
            WireId::decl(&cfg).contains("= string"),
            "{}",
            WireId::decl(&cfg)
        );
        let perform = Perform::decl(&cfg);
        assert!(perform.contains("affordance: string"), "{perform}");
        assert!(
            perform.contains("inputs: Array<ParameterBinding>"),
            "{perform}"
        );
        let snapshot = SnapshotData::decl(&cfg);
        assert!(snapshot.contains("root: WireId"), "{snapshot}");
    }

    /// The nested-tag envelope round-trips: `{"t":"lookup","q":"offers",...}` parses
    /// through the outer `t` tag and the inner `q` tag both. This is the exact shape
    /// a front-end sends, and the serde nesting is the riskiest part, so pin it.
    #[test]
    fn lookup_envelope_parses_through_both_tags() {
        let snap: ClientMsg = serde_json::from_str(r#"{"t":"lookup","q":"snapshot"}"#).unwrap();
        assert!(matches!(snap, ClientMsg::Lookup(Lookup::Snapshot)));

        let offers: ClientMsg =
            serde_json::from_str(r#"{"t":"lookup","q":"offers","clicked":"42"}"#).unwrap();
        assert!(matches!(
            offers,
            ClientMsg::Lookup(Lookup::Offers { clicked }) if clicked == WireId(42)
        ));

        let line: ClientMsg = serde_json::from_str(r#"{"t":"line","line":"look"}"#).unwrap();
        assert!(matches!(line, ClientMsg::Line { line } if line == "look"));
    }

    #[test]
    fn typed_credentials_preserve_spaces_and_redact_debug() {
        let message: ClientMsg = serde_json::from_str(
            r#"{"t":"credentials","operation":"login","username":" operator ","password":"  two words  "}"#,
        )
        .unwrap();
        let debug = format!("{message:?}");
        assert!(!debug.contains("two words"), "{debug}");
        let ClientMsg::Credentials(CredentialOp::Login { username, password }) = message else {
            panic!("expected typed login");
        };
        assert_eq!(username, " operator ");
        assert_eq!(password.expose(), "  two words  ");
    }

    /// A `Perform` message carries stable parameter ids and typed values, with no
    /// engine-defined role or fixed arity.
    #[test]
    fn perform_parses_generic_typed_bindings() {
        let give: ClientMsg = serde_json::from_str(
            r#"{"t":"perform","affordance":"give","inputs":[{"parameter":"item","value":{"kind":"entity","id":"5"}},{"parameter":"recipient","value":{"kind":"entity","id":"9"}}]}"#,
        )
        .expect("give action parses");
        assert!(matches!(
            give,
            ClientMsg::Perform(Perform { affordance, inputs })
                if affordance == "give" && inputs.len() == 2
        ));
    }

    /// The reply envelope inlines its payload under the `t` tag, and the status
    /// discriminator is the `kind` shape the client renders on.
    #[test]
    fn server_messages_serialize_to_the_wire_shape() {
        let snap = ServerMsg::Snapshot(SnapshotData {
            root: WireId(1),
            actor: WireId(7),
            entities: vec![Entity {
                id: WireId(7),
                name: "you".into(),
                kinds: vec!["player".into()],
                contents: vec![],
                details: vec![("description".into(), "a weary adventurer".into())],
            }],
        });
        let json = serde_json::to_string(&snap).unwrap();
        assert!(json.contains(r#""t":"snapshot""#));
        assert!(json.contains(r#""root":"1""#));
        // The detail bag rides the wire as ordered [label, value] pairs.
        assert!(json.contains(r#""details":[["description","a weary adventurer"]]"#));

        let offers = ServerMsg::Offers {
            clicked: WireId(42),
            offers: vec![Offer {
                affordance: "give".into(),
                display_name: "Give".into(),
                parameters: vec![ParameterDecl {
                    id: "item".into(),
                    label: "item".into(),
                    sort: ParameterSort::Entity,
                    mode: ParameterMode::Input,
                }],
                bindings: Vec::new(),
                candidates: Vec::new(),
                status: OfferStatus::Needs {
                    parameters: vec!["item".into()],
                },
            }],
        };
        let json = serde_json::to_string(&offers).unwrap();
        assert!(json.contains(r#""t":"offers""#));
        assert!(json.contains(r#""kind":"needs""#));
        assert!(json.contains(r#""parameters":["item"]"#));

        let performed = ServerMsg::Performed(Performed {
            affordance: "label".into(),
            results: vec![ParameterBinding {
                parameter: "old_label".into(),
                value: AffordanceValue::Text {
                    text: "crate".into(),
                },
            }],
        });
        let json = serde_json::to_string(&performed).unwrap();
        assert!(json.contains(r#""t":"performed""#));
        assert!(json.contains(r#""parameter":"old_label""#));
        assert!(json.contains(r#""kind":"text","text":"crate""#));
    }
}
