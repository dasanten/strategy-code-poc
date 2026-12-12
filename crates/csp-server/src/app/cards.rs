//! The routes of the Player's first-day and first-hour cards (`CONTEXT.md`: First day, First hour):
//! a line the client ticks, the first-day card dismissed, the first-hour card hidden or opened.

use axum::body::Bytes;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::Value;

use super::{fail, ApiErrorCode, ApiResult, JsonBody, Shared, User};
use crate::first_day::{dismiss_first_day, mark_first_day, read_first_day, FirstDayLine};
use crate::first_hour::hide_first_hour;

pub(super) async fn first_day_mark(
    State(state): State<Shared>,
    Extension(user): Extension<User>,
    body: Bytes,
) -> ApiResult<Response> {
    let id = user.logged_in()?.id;
    let b = JsonBody::parse(&body)?;
    let Some(line) = b.get("line").and_then(FirstDayLine::client) else {
        return Err(fail(ApiErrorCode::InvalidInput, "That line is not one the client ticks."));
    };
    let card = state
        .db(move |conn| {
            Ok(match mark_first_day(conn, id, line)? {
                Some(card) => card,
                None => read_first_day(conn, id)?,
            })
        })
        .await?;
    Ok(Json(card).into_response())
}

pub(super) async fn first_day_dismiss(
    State(state): State<Shared>,
    Extension(user): Extension<User>,
) -> ApiResult<Response> {
    let id = user.logged_in()?.id;
    let card = state.db(move |conn| Ok(dismiss_first_day(conn, id)?)).await?;
    Ok(Json(card).into_response())
}

/// Hides the first-hour card for now, or opens it again.
pub(super) async fn first_hour_hide(
    State(state): State<Shared>,
    Extension(user): Extension<User>,
    body: Bytes,
) -> ApiResult<Response> {
    let id = user.logged_in()?.id;
    let b = JsonBody::parse(&body)?;
    let Some(hidden) = b.get("hidden").and_then(Value::as_bool) else {
        return Err(fail(ApiErrorCode::InvalidInput, "Say whether the card is hidden."));
    };
    let card = state.db(move |conn| Ok(hide_first_hour(conn, id, hidden)?)).await?;
    Ok(Json(card).into_response())
}
