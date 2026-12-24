// Where the demo pages find the LDraw library and the list of its files, and whether folder listings are available.
// `web/build.sh --ldraw-url URL` writes another copy of this file into web/dist/demo/js for a published build: the library is
// served elsewhere and the model and scene lists come from index.json files (a static host cannot list a folder).
export default { ldraw: 'ldraw', manifest: 'ldraw-files.txt', lists: false };
