# Changelog

## 0.2.0 - 2027-01-02


#### Features

- **web:** publish the viewer demo with the library elsewhere
- **web:** set stage parameters and add a stage editor page
- **web:** publish a small LDraw library with the demo
- **render:** draw chrome, metal, pearl and rubber finishes
- **player:** let lights and compositions travel apart from the stage
- **stage:** add parking, race circuit, sky and space settings
- **stage:** add one sky for every hour, with a moon and night lamps

#### Fixes

- **web:** keep the stage editor out of the published demo
- **render:** keep decor objects out of the camera collision
- **stage:** paint the trail on the ground
- **web:** add the parts of the finishes model to the demo library
- **player:** keep a camera moved while looked through
- **render:** keep the whole model in the sun's shadow map
- **web:** fall back to WebGL2 when WebGPU gives no device

### Core

#### Features

- **core:** describe the surface of each LDraw finish

#### Fixes

- **core:** draw the geometry a sub-model holds in its own lines
