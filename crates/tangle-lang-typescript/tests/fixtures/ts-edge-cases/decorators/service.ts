import { Repo } from './repo';

function Injectable(): ClassDecorator {
  return () => {};
}

@Injectable()
export class Service {
  constructor(private repo: Repo) {}
}
