(() => {
  'use strict';
  const d = document;
  const $ = (s, r = d) => r.querySelector(s);
  const $$ = (s, r = d) => [...r.querySelectorAll(s)];
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;

  // Reading progress bar
  const prog = $('#progress');
  let ticking = false;
  addEventListener('scroll', () => {
    if (ticking) return;
    ticking = true;
    requestAnimationFrame(() => {
      const max = d.documentElement.scrollHeight - innerHeight;
      if (prog) prog.style.transform = `scaleX(${max > 0 ? Math.min(1, scrollY / max) : 0})`;
      ticking = false;
    });
  }, { passive: true });

  // Reveal on scroll
  const reveal = new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (e.isIntersecting) { e.target.classList.add('in'); reveal.unobserve(e.target); }
    }
  }, { threshold: 0.12 });
  $$('.reveal').forEach((el) => reveal.observe(el));

  // A soft light that follows the pointer on cards
  d.addEventListener('pointermove', (e) => {
    const c = e.target.closest && e.target.closest('.card');
    if (!c) return;
    const r = c.getBoundingClientRect();
    c.style.setProperty('--mx', e.clientX - r.left + 'px');
    c.style.setProperty('--my', e.clientY - r.top + 'px');
  }, { passive: true });

  // Copy buttons
  $$('.copy').forEach((b) => b.addEventListener('click', async () => {
    const text = $('code', b.parentElement).innerText.replace(/^\$ /gm, '');
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const t = d.createElement('textarea');
      t.value = text; d.body.append(t); t.select(); d.execCommand('copy'); t.remove();
    }
    b.textContent = 'Copied';
    b.classList.add('done');
    setTimeout(() => { b.textContent = 'Copy'; b.classList.remove('done'); }, 1600);
  }));

  // Debloat filter
  const chips = $$('.chip');
  const items = $$('.item');
  chips.forEach((c) => c.addEventListener('click', () => {
    chips.forEach((x) => x.setAttribute('aria-pressed', String(x === c)));
    const f = c.dataset.f;
    items.forEach((i) => {
      const show = f === 'all' || i.dataset.m === f;
      if (show) {
        i.hidden = false;
        requestAnimationFrame(() => i.classList.remove('out'));
      } else {
        i.classList.add('out');
        setTimeout(() => { if (i.classList.contains('out')) i.hidden = true; }, 300);
      }
    });
  }));

  // Dust that gets swept away by the pointer
  const cv = $('#dust');
  if (cv && !reduce) {
    const ctx = cv.getContext('2d');
    const colors = ['255,154,61', '242,106,46', '217,80,31', '255,200,140'];
    const mouse = { x: -999, y: -999 };
    let W = 0, H = 0, ps = [], raf = 0, inView = false;

    const init = () => {
      const dpr = Math.min(devicePixelRatio || 1, 2);
      const r = cv.getBoundingClientRect();
      W = r.width; H = r.height;
      cv.width = W * dpr; cv.height = H * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const n = Math.min(64, Math.round((W * H) / 15000));
      ps = Array.from({ length: n }, () => ({
        x: Math.random() * W, y: Math.random() * H,
        s: 3 + Math.random() * 6,
        vx: 0, vy: 0,
        bx: (Math.random() - 0.5) * 0.3, by: (Math.random() - 0.5) * 0.3,
        r: Math.random() * 6.28, vr: (Math.random() - 0.5) * 0.012,
        c: colors[(Math.random() * colors.length) | 0],
        a: 0.18 + Math.random() * 0.4,
      }));
    };

    const frame = () => {
      ctx.clearRect(0, 0, W, H);
      for (const p of ps) {
        const dx = p.x - mouse.x, dy = p.y - mouse.y, dist = Math.hypot(dx, dy) || 1;
        if (dist < 140) {
          const f = ((140 - dist) / 140) * 1.7;
          p.vx += (dx / dist) * f; p.vy += (dy / dist) * f;
        }
        p.vx *= 0.95; p.vy *= 0.95;
        p.x += p.vx + p.bx; p.y += p.vy + p.by; p.r += p.vr + p.vx * 0.01;
        if (p.x < -20) p.x = W + 20; else if (p.x > W + 20) p.x = -20;
        if (p.y < -20) p.y = H + 20; else if (p.y > H + 20) p.y = -20;
        ctx.save();
        ctx.translate(p.x, p.y); ctx.rotate(p.r);
        ctx.fillStyle = `rgba(${p.c},${p.a})`;
        ctx.fillRect(-p.s / 2, -p.s / 2, p.s, p.s);
        ctx.restore();
      }
      raf = requestAnimationFrame(frame);
    };
    const play = () => { cancelAnimationFrame(raf); if (inView && !d.hidden) raf = requestAnimationFrame(frame); };

    const hero = cv.parentElement;
    hero.addEventListener('pointermove', (e) => {
      const r = cv.getBoundingClientRect();
      mouse.x = e.clientX - r.left; mouse.y = e.clientY - r.top;
    }, { passive: true });
    hero.addEventListener('pointerleave', () => { mouse.x = mouse.y = -999; });
    new IntersectionObserver(([e]) => { inView = e.isIntersecting; play(); }).observe(hero);
    d.addEventListener('visibilitychange', play);
    let rt;
    addEventListener('resize', () => { clearTimeout(rt); rt = setTimeout(init, 200); });
    init();
  }

  // Hero demo: scan, find, clean, sweep, repeat
  const win = $('#demo');
  if (win) {
    const rows = $$('.row', win);
    const stats = $$('.stat', win);
    const el = {
      size: $('#d-size'), files: $('#d-files'), safe: $('#d-safe'),
      time: $('#d-time'), status: $('#d-status'), btn: $('#d-clean'),
    };
    const replay = $('#replay');

    if (reduce) {
      rows.forEach((r) => r.classList.add('show'));
      replay.hidden = true;
    } else {
      const paths = ['/usr/lib', '/usr/share', '/opt/apps', '/var/lib/snapd', '~/.cache/pip', '~/Downloads', '/var/log'];
      let token = 0, visible = false;
      const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
      const ease = (t) => 1 - Math.pow(1 - t, 3);
      const tween = (ms, fn, my) => new Promise((res) => {
        const t0 = performance.now();
        const step = (now) => {
          if (my !== token) return res();
          const t = Math.min(1, (now - t0) / ms);
          fn(ease(t));
          t < 1 ? requestAnimationFrame(step) : res();
        };
        requestAnimationFrame(step);
      });
      const reset = () => {
        win.classList.remove('scanning', 'sweeping');
        rows.forEach((r) => r.classList.remove('show', 'flag', 'glow', 'swept'));
        stats.forEach((s) => s.classList.remove('pop'));
        el.btn.classList.remove('ready');
        el.status.classList.remove('ok');
        el.size.textContent = '0.0 GiB';
        el.files.textContent = '0 files';
        el.safe.textContent = '0.0 GiB';
        el.time.textContent = '0.00 s';
        el.status.textContent = 'Scanning…';
      };

      const run = async () => {
        const my = ++token;
        reset();
        await sleep(350);
        if (my !== token) return;
        win.classList.add('scanning');
        rows.forEach((r, i) => setTimeout(() => { if (my === token) r.classList.add('show'); }, 250 + i * 330));
        let pi = 0;
        const pt = setInterval(() => {
          if (my !== token) return clearInterval(pt);
          el.status.textContent = 'Scanning ' + paths[pi++ % paths.length] + '…';
        }, 260);
        await tween(2300, (t) => {
          el.size.textContent = (16 * t).toFixed(1) + ' GiB';
          el.files.textContent = Math.round(281430 * t).toLocaleString('en-US') + ' files';
          el.time.textContent = (0.27 * t).toFixed(2) + ' s';
        }, my);
        clearInterval(pt);
        if (my !== token) return;

        win.classList.remove('scanning');
        el.status.textContent = 'Finished. Found 2.4 GiB you can safely clean.';
        el.status.classList.add('ok');
        rows[2].classList.add('flag', 'glow');
        rows[3].classList.add('flag');
        stats[1].classList.add('pop');
        await tween(900, (t) => { el.safe.textContent = (2.4 * t).toFixed(1) + ' GiB'; }, my);
        if (my !== token) return;

        el.btn.classList.add('ready');
        await sleep(1500);
        if (my !== token) return;

        win.classList.add('sweeping');
        await sleep(330);
        if (my !== token) return;
        rows[2].classList.add('swept');
        el.status.textContent = 'Cleaned .cache (2.4 GiB).';
        el.btn.classList.remove('ready');
        await tween(700, (t) => {
          el.safe.textContent = (2.4 * (1 - t)).toFixed(1) + ' GiB';
          el.size.textContent = (16 - 2.4 * t).toFixed(1) + ' GiB';
        }, my);
        await sleep(2600);
        if (my !== token) return;
        win.classList.remove('sweeping');
        if (visible) run();
      };

      replay.tabIndex = 0;
      replay.addEventListener('click', run);
      new IntersectionObserver(([e]) => {
        visible = e.isIntersecting;
        if (visible) run(); else token++;
      }, { threshold: 0.35 }).observe(win);
    }
  }

  // Tilt the screenshot toward the pointer
  const shot = $('.shot');
  if (shot && !reduce && matchMedia('(hover: hover)').matches) {
    const wrap = shot.parentElement;
    wrap.addEventListener('pointermove', (e) => {
      const r = wrap.getBoundingClientRect();
      const x = (e.clientX - r.left) / r.width - 0.5;
      const y = (e.clientY - r.top) / r.height - 0.5;
      shot.style.transform = `rotateY(${(x * 7).toFixed(2)}deg) rotateX(${(-y * 6).toFixed(2)}deg)`;
    });
    wrap.addEventListener('pointerleave', () => { shot.style.transform = ''; });
  }
})();
