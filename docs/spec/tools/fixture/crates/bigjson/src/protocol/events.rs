#[derive(Serialize)]
#[serde(tag = "ev")]
pub enum ServerEvent {
    #[serde(rename = "lamp.updated")]
    LampUpdated(LampUpdated),
    #[serde(rename = "lamp.gone")]
    LampGone(LampGone),
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    NotFound,
    Busy,
}
