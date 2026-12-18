//! Minimal wire-compatible subset of OR-Tools sat/cp_model.proto and sat_parameters.proto.
//! Field numbers are part of the protobuf ABI (OR-Tools 9.15).
use prost::Message;

#[derive(Clone, Message)]
pub struct Variable {
    #[prost(int64, repeated, tag = "2")]
    pub domain: Vec<i64>,
}
#[derive(Clone, Message)]
pub struct Linear {
    #[prost(int32, repeated, tag = "1")]
    pub vars: Vec<i32>,
    #[prost(int64, repeated, tag = "2")]
    pub coeffs: Vec<i64>,
    #[prost(int64, repeated, tag = "3")]
    pub domain: Vec<i64>,
}
#[derive(Clone, Message)]
pub struct Constraint {
    #[prost(int32, repeated, tag = "2")]
    pub enforcement: Vec<i32>,
    #[prost(message, optional, tag = "12")]
    pub linear: Option<Linear>,
}
#[derive(Clone, Message)]
pub struct Objective {
    #[prost(int32, repeated, tag = "1")]
    pub vars: Vec<i32>,
    #[prost(int64, repeated, tag = "4")]
    pub coeffs: Vec<i64>,
}
#[derive(Clone, Message)]
pub struct Hint {
    #[prost(int32, repeated, tag = "1")]
    pub vars: Vec<i32>,
    #[prost(int64, repeated, tag = "2")]
    pub values: Vec<i64>,
}
#[derive(Clone, Message)]
pub struct Model {
    #[prost(message, repeated, tag = "2")]
    pub vars: Vec<Variable>,
    #[prost(message, repeated, tag = "3")]
    pub constraints: Vec<Constraint>,
    #[prost(message, optional, tag = "4")]
    pub objective: Option<Objective>,
    #[prost(message, optional, tag = "6")]
    pub hint: Option<Hint>,
}
#[derive(Clone, Message)]
pub struct Parameters {
    #[prost(double, optional, tag = "36")]
    pub wall: Option<f64>,
    #[prost(double, optional, tag = "67")]
    pub deterministic: Option<f64>,
    #[prost(int32, optional, tag = "31")]
    pub seed: Option<i32>,
    #[prost(int32, optional, tag = "206")]
    pub workers: Option<i32>,
}
#[derive(Clone, Message)]
pub struct Response {
    #[prost(int32, tag = "1")]
    pub status: i32,
    #[prost(int64, repeated, tag = "2")]
    pub solution: Vec<i64>,
    #[prost(string, tag = "20")]
    pub info: String,
}
