import { apiUrl, NetworkProblem, request, type PhotoFormat, type PhotoTarget } from '../../api/client';
import { asStaff } from '../../api/staff';

/** The chosen file isn't a picture this browser can read. */
export class PhotoProblem extends Error {}

const QUALITY = 0.78;

function resize(picture: ImageBitmap, width: number, type: string): Promise<Blob> {
  const scale = Math.min(1, width / picture.width);
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(picture.width * scale);
  canvas.height = Math.round(picture.height * scale);
  canvas.getContext('2d')?.drawImage(picture, 0, 0, canvas.width, canvas.height);
  return new Promise((resolve, reject) => {
    canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new PhotoProblem())), type, QUALITY);
  });
}

/** Safari answers a request for WebP with a PNG, so ask it for JPEG instead. */
async function bestFormat(): Promise<PhotoFormat> {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 1;
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/webp'));
  return blob?.type === 'image/webp' ? 'webp' : 'jpeg';
}

/** Makes both sizes in the browser, uploads them and returns the large one's address. */
export async function uploadPhoto(file: File): Promise<string> {
  const picture = await createImageBitmap(file).catch(() => {
    throw new PhotoProblem();
  });
  const format = await bestFormat();
  const targets = await asStaff(() =>
    request<PhotoTarget[]>('/menu/photos', { method: 'POST', body: { format } }),
  );
  await Promise.all(
    targets.map(async ({ width, uploadUrl }) => {
      const type = `image/${format}`;
      const isOurs = uploadUrl.startsWith('/api/');
      const response = await fetch(isOurs ? apiUrl(uploadUrl.slice('/api'.length)) : uploadUrl, {
        method: 'PUT',
        // Another company's storage must never see our cookies.
        credentials: isOurs ? 'include' : 'omit',
        headers: { 'Content-Type': type },
        body: await resize(picture, width, type),
      }).catch(() => null);
      if (!response?.ok) throw new NetworkProblem();
    }),
  );
  picture.close();
  const largest = targets.reduce((a, b) => (b.width > a.width ? b : a));
  return largest.publicUrl;
}
