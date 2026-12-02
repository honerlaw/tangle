function helper() {}
const other = () => 1;
export function main() { return helper() ?? other(); }
