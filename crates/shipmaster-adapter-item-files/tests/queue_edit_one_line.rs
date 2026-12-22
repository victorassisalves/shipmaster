//! Item 154: parser reasons fit on a refusal's Why line.
use shipmaster_adapter_item_files::{MoveError, move_to_now};

#[test]
fn a_text_that_is_not_toml_gives_one_line() {
    let results = [
        "[queue]\r\nnow = [\r\n  \"p 1\"\r\n",
        "[queue]\nnow = [\"p 1\" \"p 2\"]\n",
        "[queue]\nnow = []\nnext = [\n  \"p 3\"\n  , \"p 4\"\n]\n",
    ]
    .map(|text| move_to_now(text, "p", "3"));
    assert_eq!(
        results,
        std::array::from_fn(|_| Err(MoveError::Unchecked(
            "not TOML: invalid array expected `]`".into()
        )))
    );
    for result in results {
        let Err(MoveError::Unchecked(why)) = result else {
            unreachable!()
        };
        assert!(!why.contains(['\r', '\n', '|', '^']));
    }
}
