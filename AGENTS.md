# Development guidance

Keep changes small and auditable. Read docs/THREAT-MODEL.md before changing authentication, networking, or unlock handling. Do not implement custom cryptography. Never log secrets or use real keys in tests. Keep local recovery available. Run cargo fmt, clippy and tests before submitting changes. Do not claim unlock success without verifying the actual local device state. Do not add dependencies without a concrete use case.
