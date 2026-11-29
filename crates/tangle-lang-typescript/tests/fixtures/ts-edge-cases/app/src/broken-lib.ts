// ./lib/util does not exist; src/lib is a real source directory, so this must not map to ./util.
import { util } from './lib/util';

export const x = util;
