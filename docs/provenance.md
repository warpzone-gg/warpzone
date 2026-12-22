# Provenance: how a Warpzone engine is made

This page is the process behind [section 1 of the baseline](warpzone-game.md#1-legally-clean-mandatory).
Every Warpzone game follows it from the first commit. It is how we can say
that an engine contains nothing from the original, and show why.

This is an engineering process, not legal advice. A clean process is evidence
of independent work, not an exemption from copyright: it lowers the risk and
cannot remove it.

## Why observation and not decompilation

The rules below follow German and EU software copyright, where this project
is run.

* Someone entitled to use a copy may **observe, study and test** how it works
  while running it, to find the ideas behind it
  ([§ 69d(3) UrhG](https://www.gesetze-im-internet.de/urhg/__69d.html)). A
  licence cannot take that away
  ([§ 69g(2)](https://www.gesetze-im-internet.de/urhg/__69g.html)).
* Decompiling is allowed only for interoperability, and the results may not
  be used to build a program of substantially similar expression
  ([§ 69e](https://www.gesetze-im-internet.de/urhg/__69e.html)). Rebuilding a
  game from its decompilation is outside that, so a written spec taken from a
  decompilation does not fix anything.
* Ideas, behaviour and data formats are free to reimplement. Code, art, music,
  levels and text are not.

## The roles

Each role is a separate person or a separate agent session. Nobody holds two.
An orchestrator that coordinates them sees status only, never content from
both sides.

| Role | Has | Never has | Produces |
|---|---|---|---|
| **Observer** | A lawful copy of the game | The engine's source | Behaviour specs |
| **Comparator** | A lawful copy, the built engine from the preview release | The engine's source | Bug reports in behaviour terms |
| **Gatekeeper** | Specs, reports and the engine's source (it runs the scans) | The game, its files or screenshots | Approval or rejection of each handoff |
| **Implementer** | Approved specs, its own repository | The game, its files, screenshots, the internet | The engine |

## What the observer may use

Allowed:

* the running game: rendered frames, audio, input timing, on-screen text;
* files the game reads and writes as **data**: saves, settings, asset
  containers, and the formats visible in them;
* traffic the game sends over the network;
* data values while it runs, such as a position or a timer, by value and never
  by reading the code that uses them;
* manuals, the publisher's documentation, and community documentation of
  observed behaviour.

Never allowed:

* decompilers, disassemblers, or stepping through machine code;
* reading scripts or bytecode that ship with the game as a guide to its logic;
* decompilation projects, leaked source, or code from any such project;
* removing or bypassing any copy protection.

## What a spec may contain

A spec describes what an outside observer can see, in our own words.

* **Yes:** rules, states and transitions as a player experiences them; measured
  speeds, distances and timings; file formats as data layouts; how to find an
  asset in the player's copy by size and hash.
* **No:** function names, addresses, code structure, pseudocode; tables or level
  data copied in bulk; any of the game's text, except short names needed to
  identify something; screenshots or audio.

Data the engine needs in bulk (levels, stat tables, scripts) is read from the
player's copy at run time, not written down.

**Specs are publishable.** Each one goes into the game's public repository under
`spec/`. If a spec could not be published, it has failed the gate.

## The wall

* **The gate checks every handoff.** Specs and bug reports reach the implementer
  only after the gatekeeper approves them.
* **What machines enforce.** The game files: a session reaches them only if the
  folders holding them are mounted for it, and they are mounted only for observers
  and comparators.
* **What is only an instruction.** Access to other GitHub repositories and to the
  internet: sessions are told not to use them beyond building, and nothing
  technical stops them. `PROVENANCE.md` must say so.
* **One-way, and logged.** Each handoff is a commit, so the record shows what
  crossed, when and who approved it.
* **Nothing old.** Earlier ports, their specs and their agent histories are
  never input to a rebuild.
* **AI memory is part of the risk.** A fresh agent is not someone who has never
  seen the code: a model can remember public code. Implementers are told not to
  reproduce anything from memory, and the gatekeeper scans the output against
  public decompilation projects and known code before every public release.
* **Outside input stays outside.** Player feedback and contributions go through
  the comparator or gatekeeper. Contributors confirm they never read the
  original's code.

## Before anything is public

The repository stays private until the gate has passed a first release:

1. no original files anywhere in the repository or its history;
2. similarity scan clean;
3. `PROVENANCE.md` complete;
4. licences of all dependencies, fonts and tools recorded.

After that, each release is public as soon as it passes the same checks.

## PROVENANCE.md

Each repository carries this file at its root, kept current:

```markdown
# Provenance
Game: <title> (<publisher>). Not affiliated with or endorsed by <publisher>.
Method: observation of a lawfully owned copy | fork of <project>
Copy observed: <store>, version <version>
Written by: AI agents (<model>) under human direction | <people>
Licence: <SPDX id>

## Who had access to what
<one line per role: what it could reach, and how that was enforced>

## How the wall is held
Enforced by machines: the game files, by which folders a session can mount.
By instruction only: access to other GitHub repositories and to the internet.

## Sources besides the running game
<manuals, published documentation, with links>

## Forked or reused code
<project, licence, why its origin qualifies, or "none">

## Known limits
<anything uncertain, stated plainly>
```

Keep it factual. Say "written from observed behaviour", not "guaranteed clean".
Licences on purely AI-written code may be hard to enforce, because such code may
have little copyright protection. That changes nothing for users: the engine
is open source either way.

## When someone objects

Take the content down first, then look at it. Rights holders and anyone else can
write to the address on the site's [legal page](/legal) without an account. Do
not argue in public, and do not delete records.
