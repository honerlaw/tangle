// Imports the compiled output, which does not exist in a fresh checkout.
const { helper } = await import('../dist/helpers.js');
console.log(helper);
