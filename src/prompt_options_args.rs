use super::PromptRun;
use aw::{Error, Result};
use aw_agent_core::TurnOptions;
#[cfg(any(feature = "structured-output", feature = "prompt-image"))]
use std::path::PathBuf;

#[derive(clap::Args, Debug, Default)]
pub(super) struct PromptOptionsArgs {
    /// Override generation for this prompt only (memory-only).
    #[arg(
        long = "model-request",
        value_name = "JSON",
        requires = "print",
        help_heading = "Provider & model"
    )]
    model_request: Option<String>,
    /// Require a fresh cached entry for this exact model and credential. Never refresh.
    #[arg(
        long = "model-require-snapshot",
        requires = "print",
        help_heading = "Provider & model"
    )]
    require_snapshot: bool,
    /// Request a strict final answer (memory-only; Responses or explicit --model-request schema_protocol).
    #[cfg(feature = "structured-output")]
    #[arg(long = "output-schema", value_name = "FILE", requires = "print")]
    output_schema: Option<PathBuf>,
    /// Supply one local PNG after the ordinary prompt (memory-only).
    #[cfg(feature = "prompt-image")]
    #[arg(long = "input-image", value_name = "PNG", requires = "print")]
    input_image: Option<PathBuf>,
    #[cfg(feature = "prompt-media")]
    #[command(flatten)]
    parts: OrderedInputs,
}

impl PromptOptionsArgs {
    pub(super) fn load(&self, run: &PromptRun) -> Result<TurnOptions> {
        let mut options = TurnOptions::default();
        let require_one_shot = || {
            if !run.memory_only {
                return Err(Error::Config(
                    "per-Turn options require --state-memory-only".into(),
                ));
            }
            if !run.local_one_shot() {
                return Err(Error::Denied(
                    "per-Turn options require a local one-shot Agent",
                ));
            }
            Ok(())
        };
        if let Some(json) = &self.model_request {
            require_one_shot()?;
            if json.len() > 64 * 1024 {
                return Err(Error::Limit("--model-request exceeds 64 KiB"));
            }
            let request = serde_json::from_str::<aw::config::RequestOptions>(json)
                .map_err(|e| Error::Config(format!("invalid --model-request: {e}")))?;
            options = options.with_generation(request);
        } else if self.require_snapshot {
            require_one_shot()?;
            options = options.with_generation(aw::config::RequestOptions::default());
        }
        #[cfg(feature = "structured-output")]
        if let Some(path) = &self.output_schema {
            require_one_shot()?;
            options.output_schema = Some(aw_agent_core::OutputSchema::from_slice(
                &super::read_bounded(path, aw_agent_core::OutputSchema::MAX_BYTES)?,
            )?);
        }
        #[cfg(feature = "prompt-image")]
        {
            if let Some(path) = &self.input_image {
                require_one_shot()?;
                options.image = Some(
                    aw_agent_core::PromptImage::png(super::read_bounded(
                        path,
                        aw_agent_core::PromptImage::MAX_BYTES,
                    )?)
                    .map_err(|error| Error::Config(error.to_string()))?,
                );
            }
            #[cfg(feature = "prompt-media")]
            if !self.parts.is_empty() {
                require_one_shot()?;
                options.parts = self.parts.load()?;
            }
        }
        Ok(options)
    }

    /// Resolve only after local one-shot checks, API overrides and model policy.
    pub(super) fn preflight(
        &self,
        run: &PromptRun,
        mut options: TurnOptions,
        profile: &aw::config::Profile,
        initial: &mut Option<String>,
        resources: &mut super::resource_cli_args::ResourcesArgs,
        project: Option<&aw::project_resources::Catalog>,
    ) -> Result<TurnOptions> {
        if !run.local_one_shot() {
            return Ok(options);
        }
        // The schema and media live outside RequestOptions. Check their
        // exact local model policy before any cache or credential lookup.
        let Some(model) = profile.model.as_deref() else {
            profile.validate_turn_options(&options)?;
            if self.require_snapshot {
                return Err(Error::Config(
                    "--model-require-snapshot needs a selected model".into(),
                ));
            }
            if run.output == aw::headless::Output::Jsonl || !options.is_empty() {
                return Err(Error::Config("model missing".into()));
            }
            *initial = Some(super::one_shot_input(
                initial.take(),
                &mut options,
                resources,
                project,
            )?);
            return Ok(options);
        };
        let validate = |options: &TurnOptions| {
            let facts = profile.validate_model_request(model, options)?;
            if run.preflight_tools
                && profile.request_tool_limit(options, &facts)
                    != aw_agent_core::provider::ToolInputLimit::Unrestricted
            {
                return Err(Error::Unavailable(
                    "this request cannot use the selected tools",
                ));
            }
            Ok(())
        };
        // Reject known incompatibilities before waiting on stdin. A rendered
        // caption can change the provider's permitted part order.
        validate(&options)?;
        #[cfg(feature = "prompt-media")]
        let parts = options.parts.len();
        *initial = Some(super::one_shot_input(
            initial.take(),
            &mut options,
            resources,
            project,
        )?);
        #[cfg(feature = "prompt-media")]
        if options.parts.len() != parts {
            validate(&options)?;
        }
        if !self.require_snapshot {
            return Ok(options);
        }
        let request = options
            .generation::<aw::config::RequestOptions>()?
            .cloned()
            .unwrap_or_default();
        let admitted =
            aw::catalog::Cache::default_user()?.admit_request(profile, model, request)?;
        // The admitted row may rule out the attached schema or media.
        let options = options.with_generation(admitted);
        validate(&options)?;
        Ok(options)
    }
}

#[cfg(feature = "prompt-media")]
use ordered::OrderedInputs;

#[cfg(feature = "prompt-media")]
mod ordered {
    use super::*;
    use aw_agent_core::{PromptMedia, PromptPart};
    use clap::{Arg, ArgAction, ArgMatches, Args, Command, FromArgMatches};

    #[derive(Debug)]
    enum Input {
        Text(String),
        Media(PathBuf),
    }

    #[derive(Debug, Default)]
    pub(super) struct OrderedInputs(Vec<Input>);

    impl OrderedInputs {
        pub(super) fn is_empty(&self) -> bool {
            self.0.is_empty()
        }

        pub(super) fn load(&self) -> Result<Vec<PromptPart>> {
            if self.0.len() > TurnOptions::MAX_INPUT_PARTS {
                return Err(Error::Limit("too many prompt parts"));
            }
            let mut remaining = TurnOptions::MAX_MEDIA_BYTES;
            self.0
                .iter()
                .map(|input| match input {
                    Input::Text(value) => Ok(PromptPart::Text(value.clone())),
                    Input::Media(path) => {
                        let bytes =
                            crate::read_bounded(path, remaining.min(PromptMedia::MAX_BYTES))?;
                        remaining -= bytes.len();
                        PromptMedia::from_bytes(bytes)
                            .map(PromptPart::Media)
                            .map_err(|error| Error::Config(error.to_string()))
                    }
                })
                .collect()
        }
    }

    impl Args for OrderedInputs {
        fn augment_args(cmd: Command) -> Command {
            let part = |name: &'static str| {
                Arg::new(name)
                    .long(name)
                    .action(ArgAction::Append)
                    .requires("print")
                    .conflicts_with("input_image")
            };
            cmd.arg(
                part("input-media")
                    .value_name("FILE")
                    .value_parser(clap::value_parser!(PathBuf))
                    .help("Append a local media file in argument order (repeatable, memory-only). Use positional - for piped text."),
            )
            .arg(part("input-text").value_name("TEXT").help(
                "Append a text part in argument order (repeatable, memory-only)",
            ))
        }

        fn augment_args_for_update(cmd: Command) -> Command {
            Self::augment_args(cmd)
        }
    }

    impl FromArgMatches for OrderedInputs {
        fn from_arg_matches(m: &ArgMatches) -> std::result::Result<Self, clap::Error> {
            // Clap retains occurrence indices across flags even with --flag=value.
            let media = m.indices_of("input-media").into_iter().flatten().zip(
                m.get_many::<PathBuf>("input-media")
                    .into_iter()
                    .flatten()
                    .cloned()
                    .map(Input::Media),
            );
            let text = m.indices_of("input-text").into_iter().flatten().zip(
                m.get_many::<String>("input-text")
                    .into_iter()
                    .flatten()
                    .cloned()
                    .map(Input::Text),
            );
            let mut parts: Vec<_> = media.chain(text).collect();
            parts.sort_unstable_by_key(|(index, _)| *index);
            Ok(Self(parts.into_iter().map(|(_, part)| part).collect()))
        }

        fn update_from_arg_matches(
            &mut self,
            m: &ArgMatches,
        ) -> std::result::Result<(), clap::Error> {
            *self = Self::from_arg_matches(m)?;
            Ok(())
        }
    }
}
