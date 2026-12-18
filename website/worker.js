// Freebuff Sites worker: this site is static, so serve the uploaded assets.
export default {
  async fetch(request, env) {
    return env.ASSETS.fetch(request);
  },
};
