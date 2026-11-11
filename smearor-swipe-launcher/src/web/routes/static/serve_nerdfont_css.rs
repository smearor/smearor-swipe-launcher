use axum::http::StatusCode;
use axum::response::IntoResponse;

pub async fn serve_static_nerdfont_css() -> impl IntoResponse {
    let css = nerd_fonts_rs::web::WEB_NERDFONT_CSS;
    (StatusCode::OK, [("content-type", "text/css")], css)
}
