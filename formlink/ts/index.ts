export const FORMLINK_VERSION = '0.1.0';

export type LinkKind = 'vector' | 'picture' | 'layout' | 'document' | 'audio' | 'video' | 'timeline';

export const LINK_KINDS: Readonly<Record<LinkKind, readonly string[]>> = {
  vector: ['svg', 'fpth'],
  picture: ['png', 'tiff', 'psd'],
  layout: ['idml', 'pdf'],
  document: ['pdf', 'docx', 'md'],
  audio: ['wav', 'flac', 'mp3'],
  video: ['mp4', 'mov', 'webm'],
  timeline: ['otio'],
};

export interface LinkAccept {
  kind: LinkKind;
  formats: string[];
}

export interface LinkApp {
  app: string;
  name: string;
  version: string;
  accepts: LinkAccept[];
  does: string[];
  running: boolean;
  installed: boolean;
  /** False for an installed app that has not run with this feature yet: open it once, then it can receive. */
  ready: boolean;
}

export interface LinkBack {
  app: string;
  document: string;
  object: string;
}

export interface LinkFile {
  name: string;
  format: string;
  sha256: string;
  size: number;
}

export interface LinkParcel {
  id: string;
  from: string;
  to: string;
  kind: LinkKind;
  title: string;
  files: LinkFile[];
  back: LinkBack | null;
  made: string;
  /** True when this answers a parcel this app sent: replace `back.object` in `back.document`. */
  returned: boolean;
}

export interface LinkOutgoing {
  name: string;
  format: string;
  data: Blob | ArrayBuffer | Uint8Array<ArrayBuffer> | string;
}

export interface LinkSend {
  to: string;
  kind: LinkKind;
  title?: string;
  files: LinkOutgoing[];
  /** This app's own object, when the other app should be able to send the work back. */
  back?: LinkBack | null;
}

export type LinkAnswer = Omit<LinkSend, 'to' | 'back'> & { back: LinkBack };

export interface LinkOptions {
  /** Where the engine's routes are; the default is `/api/link`. */
  base?: string;
  /** The app's own fetch, when its engine wants a key with every request. */
  fetch?: (url: string, init?: RequestInit) => Promise<Response>;
}

export class LinkError extends Error {
  readonly code: string;
  readonly status: number;

  constructor(message: string, code: string, status: number) {
    super(message);
    this.name = 'LinkError';
    this.code = code;
    this.status = status;
  }
}

/** Talks to this app's own engine, never to another app. */
export class LinkClient {
  private readonly base: string;
  private readonly call: (url: string, init?: RequestInit) => Promise<Response>;

  constructor(options: LinkOptions = {}) {
    this.base = (options.base ?? '/api/link').replace(/\/+$/, '');
    this.call = options.fetch ?? ((url, init) => fetch(url, init));
  }

  /** The other apps on this computer, or only those that take a kind and format. */
  async apps(kind?: LinkKind, format?: string): Promise<LinkApp[]> {
    const query = new URLSearchParams();
    if (kind) query.set('kind', kind);
    if (format) query.set('format', format);
    const text = query.toString();
    return (await this.json<{ apps: LinkApp[] }>(`/apps${text ? `?${text}` : ''}`)).apps;
  }

  /** Puts a parcel in another app's inbox and answers its id. */
  async send(parcel: LinkSend): Promise<string> {
    return this.post('/send', { to: parcel.to, back: parcel.back ?? null }, parcel);
  }

  /** Sends work back to the app it came from; `back` is the one that came with the parcel. */
  async sendBack(answer: LinkAnswer): Promise<string> {
    return this.post('/back', { back: answer.back }, answer);
  }

  async inbox(): Promise<LinkParcel[]> {
    return (await this.json<{ parcels: LinkParcel[] }>('/inbox')).parcels;
  }

  /** Takes a parcel for this window. Read its files, then `remove` it, or `release` it when it could not be opened. */
  async take(id: string): Promise<LinkParcel> {
    return this.json<LinkParcel>(`/inbox/${encodeURIComponent(id)}/take`, { method: 'POST' });
  }

  /** One file of a parcel this window has taken. */
  async file(id: string, index = 0): Promise<Blob> {
    return (await this.request(`/inbox/${encodeURIComponent(id)}/files/${index}`)).blob();
  }

  async release(id: string): Promise<void> {
    await this.request(`/inbox/${encodeURIComponent(id)}/release`, { method: 'POST' });
  }

  async remove(id: string): Promise<void> {
    await this.request(`/inbox/${encodeURIComponent(id)}`, { method: 'DELETE' });
  }

  /** Asks for the inbox now and then, and calls `changed` when the waiting parcels are not the ones it last gave. Answers how to stop. */
  watch(changed: (parcels: LinkParcel[]) => void, every = 4000): () => void {
    let stopped = false;
    let last = '';
    let timer: ReturnType<typeof setTimeout> | undefined;
    const look = async (): Promise<void> => {
      try {
        const parcels = await this.inbox();
        const ids = parcels.map((p) => p.id).join();
        if (!stopped && ids !== last) {
          last = ids;
          changed(parcels);
        }
      } catch (error) {
        if (!(error instanceof LinkError || error instanceof TypeError)) throw error;
      } finally {
        if (!stopped) timer = setTimeout(() => void look(), every);
      }
    };
    void look();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }

  private async post(path: string, head: Record<string, unknown>, parcel: Pick<LinkSend, 'kind' | 'title' | 'files'>): Promise<string> {
    const form = new FormData();
    const files = parcel.files.map(({ name, format }) => ({ name, format }));
    form.append('parcel', JSON.stringify({ ...head, kind: parcel.kind, title: parcel.title ?? '', files }));
    for (const file of parcel.files) {
      form.append('files', file.data instanceof Blob ? file.data : new Blob([file.data]), file.name);
    }
    return (await this.json<{ id: string }>(path, { method: 'POST', body: form })).id;
  }

  private async json<T>(path: string, init?: RequestInit): Promise<T> {
    return (await this.request(path, init)).json() as Promise<T>;
  }

  private async request(path: string, init?: RequestInit): Promise<Response> {
    const answer = await this.call(this.base + path, init);
    if (answer.ok) return answer;
    let said: { detail?: unknown; code?: unknown } = {};
    try {
      said = ((await answer.json()) as typeof said) ?? {};
    } catch {
      said = {};
    }
    const detail = typeof said.detail === 'string' ? said.detail : `HTTP ${answer.status}`;
    throw new LinkError(detail, typeof said.code === 'string' ? said.code : 'request', answer.status);
  }
}
