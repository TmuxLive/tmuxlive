# Chaves públicas do TmuxLive

- `release-signing.pub`: chave pública **Ed25519** (32 bytes, base64) que
  assina o `SHA256SUMS` de cada release. Ela é embutida nos binários e o
  auto-update recusa qualquer atualização sem assinatura válida. Enquanto o
  arquivo contiver `NAO-CONFIGURADA`, o auto-update fica desativado.
- `packages.asc`: chave pública **GPG** dos repositórios apt, dnf e Flatpak.

As chaves privadas correspondentes ficam apenas nos secrets do GitHub
Actions (`RELEASE_SIGNING_KEY`, `GPG_PRIVATE_KEY`). Para gerá-las, rode
`scripts/setup-release-secrets.sh`.
