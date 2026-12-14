use laravel::testing::prelude::*;

#[laravel::test]
async fn all_public_lex7_pages_render(app: Application) {
    app.get("/").await.assert_ok();
    app.get("/auditor").await.assert_ok();
    app.get("/index").await.assert_ok();
    app.get("/mcp").await.assert_ok();
}
