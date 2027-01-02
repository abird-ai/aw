//! A trusted local function, not a new grant or dispatch path.
use super::*;
use crate::TypedSchema;
use serde::de::DeserializeOwned;

pub struct ReadFunction<A, F> {
    name: String,
    description: String,
    schema: TypedSchema<A>,
    run: F,
}

#[cfg(feature = "typed")]
pub fn read<A, F, Fut, T>(name: &str, description: &str, run: F) -> Result<ReadFunction<A, F>>
where
    A: DeserializeOwned + schemars::JsonSchema,
    F: Fn(ToolContext, A) -> Fut,
    Fut: Future<Output = Result<T>>,
{
    Ok(read_with_schema(
        name,
        description,
        crate::OutputSchema::of()?,
        run,
    ))
}

pub fn read_with_schema<A, F, Fut, T>(
    name: &str,
    description: &str,
    schema: TypedSchema<A>,
    run: F,
) -> ReadFunction<A, F>
where
    A: DeserializeOwned,
    F: Fn(ToolContext, A) -> Fut,
    Fut: Future<Output = Result<T>>,
{
    ReadFunction {
        name: name.into(),
        description: description.into(),
        schema,
        run,
    }
}

struct Projected<A, F, P> {
    read: ReadFunction<A, F>,
    project: P,
}

impl<A, F> ReadFunction<A, F> {
    /// Only the projected content enters the model-visible result.
    pub fn project<P, Fut, T>(self, project: P) -> impl Tool
    where
        A: DeserializeOwned + 'static,
        F: Fn(ToolContext, A) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<T>> + Send,
        P: Fn(&T) -> ToolOutput + Send + Sync + 'static,
    {
        Projected {
            read: self,
            project,
        }
    }
}
impl<A: DeserializeOwned, F> ReadFunction<A, F> {
    fn decode(&self, args: &Value) -> Result<A> {
        if !self.schema.accepts(args) {
            return Err(Error::Denied("invalid function arguments"));
        }
        A::deserialize(args)
            .map_err(|_| Error::Denied("function arguments do not match local type"))
    }
}
impl<A, F, P, Fut, T> Tool for Projected<A, F, P>
where
    A: DeserializeOwned + 'static,
    F: Fn(ToolContext, A) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<T>> + Send,
    P: Fn(&T) -> ToolOutput + Send + Sync + 'static,
{
    fn reusable_read(&self) -> bool {
        true
    }
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.read.name.clone(),
            description: self.read.description.clone(),
            parameters: self.read.schema.schema().clone(),
            effect: ToolEffect::Read,
        }
    }
    fn validate(&self, args: &Value) -> Result<()> {
        self.read.decode(args).map(drop)
    }
    fn execute<'a>(&'a self, ctx: ToolContext, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            ctx.check_cancellation()?;
            let budget = ctx.result_budget_bytes;
            let input = self.read.decode(args)?;
            let result = (self.read.run)(ctx, input).await?;
            let output = (self.project)(&result);
            output.require_exact(budget)?;
            Ok(output)
        })
    }
}
