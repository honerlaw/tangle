import { memo } from "react";
declare const cond: boolean;
declare function f(): void;
declare function g(): void;
export const A = memo(() => null);
export const B = cond ? f : g;
export const C = (() => 1) as unknown;
export const D = (() => 1);
export const E = (() => 1) satisfies unknown;
