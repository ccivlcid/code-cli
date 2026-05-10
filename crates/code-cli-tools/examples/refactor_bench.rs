#[path = "refactor_bench/fake_ast_grep.rs"]
mod fake_ast_grep;
#[path = "refactor_bench/fixture.rs"]
mod fixture;
#[path = "refactor_bench/real_ast_grep.rs"]
mod real_ast_grep;
#[path = "refactor_bench/support.rs"]
mod support;

#[tokio::main(flavor = "current_thread")]
async fn main() -> support::BenchResult<()> {
    support::run().await
}
