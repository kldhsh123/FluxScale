# FlyHigh Engine 0.25.0

Source snapshot from [getflyhigh/flyhigh-engine](https://github.com/getflyhigh/flyhigh-engine), commit f1c4db41bcc291429d3142b73ff17f2dc55eb02a. FluxScale includes the engine and options crates, shaders, models and notices. The workspace members were reduced to those two crates. See [NOTICE](NOTICE), [Apache 2.0](LICENSE) and the [separate terms for the model](models/WEIGHTS_LICENSE.md).

Local change to `pacer/mod.rs`: FluxScale supplies the Windows display period until the first confirmed display sample. The optional hint leaves the upstream policy unchanged for callers without a hint. The host reads Auto inputs for diagnostics. Keep these two methods when updating the snapshot.
