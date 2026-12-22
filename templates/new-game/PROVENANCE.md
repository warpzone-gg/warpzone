# Provenance

Keep this file factual and current: `docs/provenance.md` in the platform's
repository explains every part. Say "written from observed behaviour", not
"guaranteed clean". Replace everything in angle brackets.

Game: <title> (<publisher>). Not affiliated with or endorsed by <publisher>.
Method: observation of a lawfully owned copy | fork of <project>
Copy observed: <store>, version <version>
Written by: AI agents (<model>) under human direction
Licence: MIT OR Apache-2.0

## Who had access to what

| Role | Could reach | Could not reach | How that was enforced |
|---|---|---|---|
| Observer | a lawful copy of the game | the engine's source | <how> |
| Comparator | a lawful copy, the built engine from the preview release | the engine's source | <how> |
| Gatekeeper | specs, reports, the engine's source (it runs the scans) | the game, its files, screenshots | <how> |
| Implementer | approved specs, this repository | the game, its files, screenshots | which folders the session can mount |

## How the wall is held

* **Enforced by machines:** the game files. They exist only in folders that
  observer and comparator sessions mount; the sessions of the other roles do not
  have them.
* **By instruction only:** access to other GitHub repositories and to the
  internet. Sessions are told not to use them beyond building, and nothing
  technical stops them. <say what was observed or logged, if anything>

## Sources besides the running game

<manuals, published documentation, with links, or "none">

## Forked or reused code

<project, licence, why its origin qualifies, or "none">

## Known limits

<anything uncertain, stated plainly>
