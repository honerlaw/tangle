import { User } from './user';

export type Role = 'admin' | 'member';

export function owner(): User | undefined {
  return undefined;
}
