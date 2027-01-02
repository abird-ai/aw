//! A trusted local function, not a new grant or dispatch path.
use super::*;
use crate::TypedSchema;
use serde::de::DeserializeOwned;

pub struct ReadFunction<A, F> {
    name: Arc<str>,
    description: Arc<str>,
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
            name: self.read.name.to_string(),
            description: self.read.description.to_string(),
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

/// A local typed Read with a fresh handler per Agent. `make` is synchronous
/// setup only: no effects, grants or credentials. It runs lazily on first use,
/// never during discovery, argument validation or specialist preparation.
#[cfg(feature = "typed")]
pub fn read_factory<A, M, F, Fut, T, P>(
    name: &str,
    description: &str,
    make: M,
    project: P,
) -> Result<impl Tool>
where
    A: DeserializeOwned + schemars::JsonSchema + 'static,
    M: Fn() -> F + Send + Sync + 'static,
    F: Fn(ToolContext, A) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<T>> + Send + 'static,
    T: 'static,
    P: Fn(&T) -> ToolOutput + Send + Sync + 'static,
{
    Ok(read_factory_with_schema(
        name,
        description,
        crate::OutputSchema::of()?,
        make,
        project,
    ))
}

/// The same execution-local Read, using an already compiled contract. No
/// schema derivation or per-execution schema compilation is required.
pub fn read_factory_with_schema<A, M, F, Fut, T, P>(
    name: &str,
    description: &str,
    schema: TypedSchema<A>,
    make: M,
    project: P,
) -> impl Tool
where
    A: DeserializeOwned + 'static,
    M: Fn() -> F + Send + Sync + 'static,
    F: Fn(ToolContext, A) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<T>> + Send + 'static,
    T: 'static,
    P: Fn(&T) -> ToolOutput + Send + Sync + 'static,
{
    let (name, description) = (Arc::<str>::from(name), Arc::<str>::from(description));
    let (make, project) = (Arc::new(make), Arc::new(project));
    let bind = move || -> Arc<dyn Tool> {
        let (make, project) = (make.clone(), project.clone());
        let handler = std::sync::OnceLock::new();
        let read = ReadFunction {
            name: name.clone(),
            description: description.clone(),
            schema: (*schema).clone().typed(),
            run: move |ctx, args: A| handler.get_or_init(|| make())(ctx, args),
        };
        Arc::new(read.project(move |result| project(result)))
    };
    Factory {
        prototype: bind(),
        bind: Box::new(bind),
    }
}

pub(super) struct Factory {
    prototype: Arc<dyn Tool>,
    pub(super) bind: Box<dyn Fn() -> Arc<dyn Tool> + Send + Sync>,
}
impl Tool for Factory {
    fn reusable_read(&self) -> bool {
        true
    }
    fn spec(&self) -> ToolSpec {
        self.prototype.spec()
    }
    fn validate(&self, args: &Value) -> Result<()> {
        self.prototype.validate(args)
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async { Err(Error::Denied("Read factory requires an Agent instance")) })
    }
}
