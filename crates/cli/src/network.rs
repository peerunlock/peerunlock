//! CLI status fan-out.

use std::{collections::BTreeMap, net::SocketAddr};

use iroh::{Endpoint, EndpointId};
pub use peerunlock_client::{
    Observation, OutcomeUnknown, PeerConnection, QueryError, SubmissionConnection, address,
    connect, current_path, endpoint, error_text, ping, query, status,
};
use tokio::task::JoinSet;

pub async fn statuses(
    ep: &Endpoint,
    targets: BTreeMap<String, EndpointId>,
    direct: Option<SocketAddr>,
) -> Result<BTreeMap<String, Result<Observation, QueryError>>, &'static str> {
    const CONCURRENT: usize = 4;
    let mut targets = targets.into_iter();
    let mut workers = JoinSet::new();
    let mut results = BTreeMap::new();
    loop {
        while workers.len() < CONCURRENT {
            let Some((name, server)) = targets.next() else {
                break;
            };
            let ep = ep.clone();
            workers.spawn(async move { (name, query(&ep, address(server, direct)).await) });
        }
        let Some(result) = workers.join_next().await else {
            break;
        };
        let (name, observation) = result.map_err(|_| "status worker terminated unexpectedly")?;
        results.insert(name, observation);
    }
    Ok(results)
}
