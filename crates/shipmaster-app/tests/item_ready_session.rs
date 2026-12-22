//! Item 154: the item-ready session guard is available before the command.
use shipmaster_app::rules::{Environment, SessionCommand, session_refusal};
use shipmaster_core::item_ready_session_refusal;

#[test]
fn item_ready_refuses_inside_an_agent_session() {
    assert_eq!(
        session_refusal(SessionCommand::ItemReady, &Environment::default()),
        None
    );
    let direct = item_ready_session_refusal("SHIPMASTER_SESSION");
    let guarded = session_refusal(
        SessionCommand::ItemReady,
        &Environment {
            agent_session: true,
        },
    )
    .unwrap();
    for refusal in [direct, guarded] {
        assert_eq!(
            refusal.what(),
            "shipmaster item ready does not run inside an agent session that shipmaster started"
        );
        assert_eq!(refusal.by(), "shipmaster");
        assert_eq!(
            refusal.why(),
            "SHIPMASTER_SESSION or ORQ_SESSION is set, and shipmaster sets both in every agent session it starts; a session never puts a card in the queue for a person"
        );
        assert_eq!(
            refusal.next(),
            "run shipmaster item ready from your own shell, outside every agent session; if this shell is not one, run unset SHIPMASTER_SESSION ORQ_SESSION, then run shipmaster item ready again"
        );
        assert_eq!(refusal.code(), "item_in_agent_session");
        assert!(refusal.args().is_empty());
        assert_eq!(
            refusal.text(),
            format!(
                "shipmaster refused: {}\nWhy: {}\nNext: {}",
                refusal.what(),
                refusal.why(),
                refusal.next()
            )
        );
    }
}
