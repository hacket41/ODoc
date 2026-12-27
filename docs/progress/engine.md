# engine

`settings`: the settings file. `keys`: API keys. `provider`: the list of
providers, and the client for each. `pace`: evens out a streamed answer.

## Rules
- A new vault is suggested at `~/ODocVault` (`suggested_vault`).
- Change settings with `Settings::update`, which reads the file again first: the
  desktop app and the command line may both be open.
- Never change a provider's `id`: it is stored in settings.
- Never move someone from a local model to a hosted one by themselves.
- Old fields stay in `Settings`, are read by `migrate`, and are not written.

## State
Done and tested. Which Gemini models are free changes often: check `prefer`
against ai.google.dev/gemini-api/docs/pricing now and then.
