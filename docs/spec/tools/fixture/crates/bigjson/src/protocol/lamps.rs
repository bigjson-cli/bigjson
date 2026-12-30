#[derive(Serialize)]
pub struct LampListAnswer {
    pub lamps: Vec<LampInfo>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LampInfo {
    pub name: String,
    pub state: LampState,
    pub used_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LampState {
    Off,
    On,
    Broken,
}
