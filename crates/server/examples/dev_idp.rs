//! `cargo run -p recall-server --example dev_idp`, then start the server with
//! OIDC_ISSUER=http://127.0.0.1:4000 OIDC_CLIENT_ID=recall

#[path = "../tests/support/idp.rs"]
mod idp;

#[tokio::main]
async fn main() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:4000").await.unwrap();
    println!("test provider at http://127.0.0.1:4000");
    idp::serve(listener).await;
}
