import { RequestError } from './client.ts';
import type { ErrorReport } from './protocol/index.ts';
import { createSocketTransport } from './socket.ts';
import { told } from './text.ts';
import * as dropping from './texts/dropping.ts';
import type { Transport } from './transport.ts';

/** What the page needs from outside. The product and the demo each have one. */
export interface Backend {
  /** A new connection. Called again after a lost one. */
  connect(): Transport;
  /**
   * Copies a dropped file to the server and gives the path of the copy. Rejects
   * with a `RequestError`. An aborted `signal` ends the request; the code is then
   * `cancelled`.
   */
  upload(file: File, signal?: AbortSignal): Promise<string>;
}

/** WebSocket and `POST /upload` of the server that served the page. */
export function serverBackend(): Backend {
  return { connect: () => createSocketTransport(`ws://${location.host}/ws`), upload };
}

async function upload(file: File, signal?: AbortSignal): Promise<string> {
  // Half of a surrogate pair is possible in a name, but not in a URL encoding.
  const name = encodeURIComponent(file.name.replace(/\p{Surrogate}/gu, '\ufffd'));
  try {
    const response = await fetch('/upload', {
      method: 'POST',
      headers: { 'X-File-Name': name },
      body: file,
      ...(signal && { signal }),
    });
    if (response.ok) return ((await response.json()) as { path: string }).path;
    // Only a failed upload has JSON. The pages for 401 and 403 are plain text.
    const report = (await response.json().catch(() => null)) as ErrorReport | null;
    throw new RequestError(
      report?.code ?? 'upload',
      report?.message != null ? told(report.message) : dropping.refused(response.status),
    );
  } catch (error) {
    if (error instanceof RequestError) throw error;
    if (signal?.aborted) throw new RequestError('cancelled', dropping.copyStopped);
    throw new RequestError('upload', dropping.connectionLost);
  }
}
