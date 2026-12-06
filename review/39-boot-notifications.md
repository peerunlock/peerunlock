# Review 39 — Optional early-boot notifications

**Closed.** The maintainer accepted an independent systemd initrd service that publishes an HTTPS notification to ntfy. Remote and local unlocking proceed independently of notification delivery. The operator can use any enrolled client to authenticate the pinned server and check for a pending unlock request. [NixOS notification recipe](../docs/NIXOS.md#optional-ntfy-boot-notification) · [PeerUnlock user flow](../docs/USER-FLOWS.md#2-unlocking)

## Maintainer-confirmed results

The maintainer confirmed successful notification delivery from both physical NixOS servers.

- **TPM-backed credential.** The maintainer provisioned the encrypted notification credential. The service published from the initrd, the operator received the notification on their phone, and the service terminated successfully after delivery.
- **Ordinary initrd secret with stock systemd-boot.** On the second server, an attempt with `LoadCredential` failed during credential setup. The exact cause was not established. In the successful deployment, NixOS provisioned `/etc/ntfy.conf` through `boot.initrd.secrets`, the notifier started after `initrd-nixos-copy-secrets.service`, and curl read the file directly.

## Accepted configuration

The deployment uses the configured hostname as the title, the `lock` tag and the body `Server booted.` Sending the hostname to the provider is an intentional operator choice. Omitting the title header keeps the hostname out of the message. The alert alone establishes neither server identity nor unlock readiness.

Both variants post directly to ntfy with normal TLS verification. On the stock systemd-boot server, anyone with a copy of the installed initrd can recover the private topic URL and publisher token. The TPM variant embeds only the encrypted notification credential.

If power returns before upstream connectivity, the service sleeps for 5, 10, 20, 40 and then 60 seconds after failed attempts. Retries continue at the capped interval with no overall deadline. A completed HTTP 2xx response ends the loop. Systemd stops any active request or sleep before switch-root or shutdown. [Deployment configuration](../docs/NIXOS.md#optional-ntfy-boot-notification)
