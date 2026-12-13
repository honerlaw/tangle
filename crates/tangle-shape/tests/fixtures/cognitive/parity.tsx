// Parity fixtures for `cognitive-complexity`: every function here is scored by tangle and by
// eslint-plugin-sonarjs 4.2.2 at threshold 0, and the two must agree exactly.

// The whitepaper's sumOfPrimes: sonarjs scores 7.
export function sumOfPrimes(max: number): number {
  let total = 0;
  OUT: for (let i = 1; i <= max; ++i) {
    for (let j = 2; j < i; ++j) {
      if (i % j === 0) {
        continue OUT;
      }
    }
    total += i;
  }
  return total;
}

// The whitepaper's getWords: sonarjs scores 1.
export function getWords(number: number): string {
  switch (number) {
    case 1:
      return "one";
    case 2:
      return "a couple";
    case 3:
      return "a few";
    default:
      return "lots";
  }
}

export function elseChains(a: number): string {
  if (a > 10) {
    return "big";
  } else if (a > 5) {
    return "medium";
  } else if (a > 0) {
    if (a === 1) {
      return "one";
    }
    return "small";
  } else {
    return "none";
  }
}

export function logicalRuns(a: boolean, b: boolean, c: boolean, d: boolean, e?: string): boolean {
  const x = a && b && c;
  const y = a || b || c;
  const z = a && b || c && d;
  const w = (a && (b || c)) && d;
  const v = e ?? "fallback";
  const u = !(a && b) || (c && !d);
  let t = a;
  t &&= b;
  t ||= c;
  return x || y || z || w || v === "x" || u || t;
}

export function ternaries(a: number): string {
  return a > 0 ? (a > 10 ? "big" : "small") : a < -10 ? "very negative" : "negative";
}

export function loopsAndCatch(items: string[]): number {
  let n = 0;
  for (const item of items) {
    while (n < item.length) {
      do {
        n++;
      } while (n % 2 === 0);
    }
  }
  for (const key in { a: 1 }) {
    if (key) {
      n++;
    }
  }
  try {
    JSON.parse(items[0] ?? "");
  } catch (error) {
    if (error instanceof SyntaxError) {
      n--;
    }
  } finally {
    n++;
  }
  return n;
}

export function nestedCallbacks(rows: number[][]): number {
  let total = 0;
  rows.forEach((row) => {
    row.forEach(function inner(cell) {
      if (cell > 0) {
        total += cell;
      }
    });
    if (row.length > 2) {
      total++;
    }
  });
  if (total > 100) {
    for (const r of rows) {
      if (r.length === 0) {
        total--;
      }
    }
  }
  const handler = () => (total > 5 ? 1 : 0);
  return total + handler();
}

export function recursive(n: number): number {
  if (n <= 1) {
    return 1;
  }
  return n * recursive(n - 1);
}

export function labelled(grid: number[][]): number {
  let found = -1;
  outer: for (const row of grid) {
    for (const cell of row) {
      if (cell < 0) {
        break outer;
      }
      if (cell === 0) {
        continue;
      }
      found = cell;
    }
  }
  return found;
}

export class Account {
  balance = 0;
  private readonly guard = (amount: number) => (amount > 0 && amount < 1000 ? amount : 0);

  deposit(amount: number): void {
    if (amount > 0 && Number.isFinite(amount)) {
      this.balance += this.guard(amount);
    } else {
      throw new Error("bad amount");
    }
  }

  get overdrawn(): boolean {
    return this.balance < 0 || (this.balance === 0 && false);
  }
}

export const handlers = {
  onClick(event: { shiftKey: boolean; altKey: boolean }): number {
    if (event.shiftKey && event.altKey) {
      return 2;
    }
    return event.shiftKey ? 1 : 0;
  },
  onKey: function (key: string): boolean {
    return key === "a" || key === "b";
  },
};

export function List({ items, loading, error }: { items: string[]; loading: boolean; error?: string }) {
  if (loading) {
    return <p>loading</p>;
  }
  return (
    <ul>
      {error && <li>{error}</li>}
      {items.length > 0 && !loading && <li>first: {items[0]}</li>}
      {(loading || error) && <li>busy</li>}
      {items.length === 0 && (loading ? <li>wait</li> : <li>empty</li>)}
      {items.map((item) => (item ? <li key={item}>{item}</li> : null))}
    </ul>
  );
}

export function deep(a: number, b: number, c: number): number {
  if (a > 0) {
    for (let i = 0; i < b; i++) {
      while (c > i) {
        if (a > c && b > c) {
          switch (c % 3) {
            case 0:
              c -= a > 1 ? 2 : 1;
              break;
            default:
              c--;
          }
        }
      }
    }
  }
  return c;
}

export default function (x: number): number {
  return x > 0 ? x : -x;
}

export const anonymousTop = [1, 2, 3].map((n) => (n > 1 ? n : 0));

export async function* generate(limit: number) {
  for (let i = 0; i < limit; i++) {
    if (i % 2) {
      yield i;
    }
  }
}

export function guarded(input?: { value?: number }): number {
  const value = input?.value ?? 0;
  if (!input || value < 0) {
    return 0;
  }
  return value > 10 && value < 20 ? value : 0;
}
