# TmuxLive public keys

- `release-signing.pub`: **Ed25519** public key (32 bytes, base64) that signs
  each release's `SHA256SUMS`. It is embedded in the binaries, and auto-update
  refuses any update without a valid signature. While the file contains
  `NAO-CONFIGURADA`, auto-update is disabled.
- `packages.asc`: **GPG** public key for the apt, dnf and Flatpak repositories.

The matching private keys live only in GitHub Actions secrets
(`RELEASE_SIGNING_KEY`, `GPG_PRIVATE_KEY`). To generate them, run
`scripts/setup-release-secrets.sh`.
