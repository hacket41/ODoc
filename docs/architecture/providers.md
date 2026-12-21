# Adding a provider

## A server with an OpenAI or Anthropic style API, for yourself
No code. See "Your own providers" in [the guide](../guide/providers.md).

## The same, for everyone
Add an entry to `built_in()` in `crates/engine/src/provider.rs`:

```rust
hosted(
    "example",                       // id: stored in settings, never change it
    "Example AI",                    // name to show
    "https://api.example.com/v1",
    "EXAMPLE_API_KEY",               // environment variable for the key
    "example.com/keys",              // where to get a key
    "Paid by use.",                  // what to know before choosing it
    &["small"],                      // parts of names of good first models
),
```

Both interfaces build their forms from this: the list, the key field, the address
field and the texts. Nothing else changes.

## A new kind of API over HTTP
1. In `crates/llm-hosted/src`, add a file that implements `Dialect`: the path, the
   request body, and how to read a reply and a stream event. Retries, errors, key
   handling and streaming are in `client.rs` and stay as they are.
2. Add a variant to `Protocol` and an arm to `Provider::connect`, both in
   `crates/engine/src/provider.rs`.
3. Test it with `stand_in`, as the tests in `client.rs` do.

## Something that is not HTTP
Implement `LlmClient` (three methods, in `crates/agent_core/src/ports.rs`) in a
crate of its own, as `llm-ollama` does. Then do step 2.
