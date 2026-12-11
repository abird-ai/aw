import { defineTool, serveExtension } from "./sdk.mts";

await serveExtension({
  name: "ts-hello",
  revision: "v1",
  tools: {
    echo: defineTool({
      description: "Echo one short message.",
      input_schema: {
        type: "object",
        properties: { message: { type: "string", maxLength: 80 } },
        required: ["message"],
        additionalProperties: false,
      },
      parse(args) {
        if (
          Object.keys(args).length !== 1 || typeof args.message !== "string" || [...args.message].length > 80
        ) {
          throw new TypeError("expected one short message");
        }
        return args.message;
      },
      run(message) {
        return { content: `Echo: ${message}`, is_error: false };
      },
    }),
  },
  hooks: { prompt: ({ prompt }) => prompt !== "deny" },
  prompts: {
    hello: {
      description: "Render a greeting as inert text.",
      arguments: ["name"],
      render: ({ name }) => `Hello, ${name}!`,
    },
  },
});
