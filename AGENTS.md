# DWM3001C crates

`README.md` lists the crates and the examples.

- **What this is**: Rust support for Qorvo's DWM3001C ultra-wideband module, its DWM3001CDK dev kit and the DW3110 radio inside it, for Embassy: an async radio driver, two board crates and FiRa-style ranging sessions.
- **What this is not**: support for other UWB chips, modules or boards, or for a framework other than Embassy. Another chip, such as the QM33110, needs an issue that the owner agreed to first. Turn such a request down and say so.
- **Checks**: `.nightshift/check` holds the command that runs the repository's checks, `scripts/check.sh`. CI runs the same script. Run all of it before you commit, and it passes before a change is done. With `ns` installed, run it as `ns check`, which a hook asks for when a session that changed files finishes without it. `scripts/check.sh workspace` or `scripts/check.sh ble` runs one half, only for while you work: the Bluetooth examples in the second use the crates of the first. A new file needs a pattern in the `changes` job of `.github/workflows/ci.yml`.
- **Coding standards**: `docs/CODING_STANDARDS.md`. Read that file before you change code, every time.
- **Boards**: you may flash a DWM3001CDK that is connected to this computer at any time, without asking. Flashing overwrites the program on it, and the examples also set the chip's UICR for good. `docs/agents/how-to-run.md` says how to find the right board, what to do when its probe is busy, and how to leave it: a program goes on running, and sending, after you stop `probe-rs`. Run a change that needs hardware on a board and say what you saw. If you did not, write "not tested on a board" in the pull request.
- **Transmit power**: regulations limit it, so no change and no test raises it, for UWB or Bluetooth. Examples and tests on a board keep `TxPower::Factory`, the default. Never run `transmit_carrier` or `repeat_frame` on a board, or write a transmitter register with `write_register`: they are for a shielded lab.
- **Qorvo's driver**: never copy its code, because its licence allows it only for Qorvo chips. Write from the DW3000 User Manual, and test on a board.
- **Owner's approval**: `.github/CODEOWNERS` lists the files whose changes the owner approves. When you change one, say so in the pull request, and do not merge it until the owner has told you that they approve it. No branch rule stops you. Agents work under the owner's account, so a review or a comment from an agent is not that approval.
- **Titles**: the title of a commit is a [Conventional Commit](https://www.conventionalcommits.org), `type(scope): subject`, with `!` before the colon for a breaking change, and its pull request has the same title. Pull requests are squash-merged, so the title is the commit on `main`, and release-please works out the next version from it.
- **Issues**: each change closes an issue, with the line `Closes #<number>` in its commit's body and at the end of its pull request's. With no issue for the work, open one first. Only a release closes none.
- **One commit**: a pull request holds exactly one commit. Amend it for a later change, and rebase onto the base branch instead of merging it in.
- **Checks of these three**: `Conventional Commit title`, `Closes an issue` and `One commit`, a workflow each.
- **Releases**: only the owner releases. Never merge the pull request of release-please, `chore(main): release …`: that publishes the crates to crates.io, which cannot be undone. `docs/agents/deploy.md` says more.
- **Project pages**: `docs/agents/` says what the repository is built with and how to run it.
- **Stages**: a change goes from intent to spec, plan, build, verify and review. Each stage has a skill, `ns-sdlc-<stage>`, and a small change can start at build.
