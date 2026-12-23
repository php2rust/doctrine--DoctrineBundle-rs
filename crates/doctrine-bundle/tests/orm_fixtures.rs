//! The upstream fixture classes the tests use as PHP classes: what PHP
//! said of them when `data/orm_fixtures.json` was recorded
//! (`scripts/record.sh orm-fixtures`), declared as a derive macro would
//! declare them, with their methods' bodies (decision D2 of
//! php2rust-doctrine-orm). Their files are upstream's
//! (`scripts/fetch-upstream.sh`).
//!
//! Upstream: none

use std::sync::Once;

use php2rust_doctrine_orm::object::{EntityObject, register_method, void_method};
use symfony_doctrine_bridge::test::recorded_classes;

/// `Article::class` (tests/Repository/Fixtures/Article.php).
pub const ARTICLE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\Repository\\Fixtures\\Article";

/// `Post::class` (tests/ArgumentResolver/Fixtures/Post.php).
pub const POST: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\ArgumentResolver\\Fixtures\\Post";

/// Upstream's directory (`UPSTREAM` in the recording), with `/`.
pub fn upstream() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../upstream/doctrine/doctrine-bundle"
    )
    .replace('\\', "/")
}

/// The path of `relative` in upstream's directory.
pub fn path(relative: &str) -> String {
    format!("{}/{relative}", upstream())
}

/// Declares the fixture classes, once.
pub fn declare() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        recorded_classes::declare(
            &include_str!("data/orm_fixtures.json").replace("UPSTREAM", &upstream()),
        )
        .unwrap();
        // public function __construct(public int $id, public string $title)
        register_method(
            ARTICLE,
            "__construct",
            void_method(|this, call| {
                let article = this.downcast_ref::<EntityObject>().unwrap();
                article.assign("id", call.argument(0))?;
                article.assign("title", call.argument(1))?;
                Ok(())
            }),
        );
        // public function __construct(public string $title)
        register_method(
            POST,
            "__construct",
            void_method(|this, call| {
                let post = this.downcast_ref::<EntityObject>().unwrap();
                post.assign("title", call.argument(0))?;
                Ok(())
            }),
        );
    });
}
