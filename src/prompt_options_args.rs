#[cfg(any(feature = "structured-output", feature = "prompt-image"))]
use aw::Error;
use aw::Result;
use aw_agent_core::TurnOptions;
#[cfg(any(feature = "structured-output", feature = "prompt-image"))]
use std::path::PathBuf;

#[derive(clap::Args, Debug, Default)]
pub(super) struct PromptOptionsArgs {
    /// Validate the final answer against a strict object schema (memory-only Responses).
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
    pub(super) fn load(&self, memory_only: bool) -> Result<TurnOptions> {
        #[cfg(any(feature = "structured-output", feature = "prompt-image"))]
        {
            let mut options = TurnOptions::default();
            let require_memory = || {
                if memory_only {
                    Ok(())
                } else {
                    Err(Error::Denied(
                        "per-Turn input parts and answer schema require --state-memory-only",
                    ))
                }
            };
            #[cfg(feature = "structured-output")]
            if let Some(path) = &self.output_schema {
                require_memory()?;
                options.output_schema = Some(aw_agent_core::OutputSchema::from_slice(
                    &super::read_bounded(path, aw_agent_core::OutputSchema::MAX_BYTES)?,
                )?);
            }
            #[cfg(feature = "prompt-image")]
            {
                if let Some(path) = &self.input_image {
                    require_memory()?;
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
                    require_memory()?;
                    options.parts = self.parts.load()?;
                }
            }
            Ok(options)
        }
        #[cfg(not(any(feature = "structured-output", feature = "prompt-image")))]
        {
            let _ = memory_only;
            Ok(Default::default())
        }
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
