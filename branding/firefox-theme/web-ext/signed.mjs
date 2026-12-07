// Fetches the file Mozilla signed for a version of the theme sent earlier,
// e.g. by a run that stopped waiting for Mozilla's approval: Mozilla takes
// each version only once. Uses web-ext's own client and key handling.
//
// Usage: node signed.mjs ADDON_ID VERSION DOWNLOAD_DIR, with the key in
// WEB_EXT_API_KEY and WEB_EXT_API_SECRET as for web-ext.
// Exit 0: the signed file is in DOWNLOAD_DIR. 3: Mozilla has no such version
// (send it). 1: refused, still waiting after 40 minutes, or an error.
import Client, { JwtApiAuth } from 'web-ext/util/submit-addon';

const [id, version, dir] = process.argv.slice(2);
const client = new Client({
  apiAuth: new JwtApiAuth({
    apiKey: process.env.WEB_EXT_API_KEY,
    apiSecret: process.env.WEB_EXT_API_SECRET,
  }),
  baseUrl: new URL('https://addons.mozilla.org/api/v5/'),
  approvalCheckInterval: 30_000,
  approvalCheckTimeout: 40 * 60_000,
  downloadDir: dir,
  userAgentString: 'sterenn-theme-signing',
});

try {
  // "v" makes Mozilla read it as a version number, not a database id
  const response = await client.fetch(new URL(`addon/${id}/versions/v${version}/`, client.apiUrl));
  if (response.status === 404) {
    process.exit(3);
  }
  if (!response.ok) {
    throw new Error(`Mozilla answered ${response.status} about version ${version}`);
  }
  const { file } = await response.json();
  if (file?.status === 'disabled') {
    throw new Error(`Mozilla refused or disabled version ${version}`);
  }
  console.log(`Version ${version} was sent before; Mozilla's review: ${file?.status}`);
  const url = file?.status === 'public'
    ? file.url
    : await client.waitForApproval(id, `v${version}`, 'https://addons.mozilla.org/developers/addons');
  await client.downloadSignedFile(new URL(url), id);
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
