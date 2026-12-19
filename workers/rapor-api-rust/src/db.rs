use worker::*;
use serde::de::DeserializeOwned;
use serde::Serialize;
use worker::d1::D1Database;

pub fn db(env: &Env) -> Result<D1Database> {
    env.d1("DB")
}

pub async fn first<T: DeserializeOwned>(stmt: worker::d1::D1PreparedStatement) -> Result<Option<T>> {
    Ok(stmt.first::<T>(None).await?)
}

pub async fn all<T: DeserializeOwned>(stmt: worker::d1::D1PreparedStatement) -> Result<Vec<T>> {
    let res = stmt.all().await?;
    Ok(res.results::<T>()?)
}

pub async fn run(stmt: worker::d1::D1PreparedStatement) -> Result<()> {
    stmt.run().await?;
    Ok(())
}
