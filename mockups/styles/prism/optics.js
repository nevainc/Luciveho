// Only the rim refracts. The browser samples the gallery below the glass
// directly, so scrolling needs neither DOM clones nor frame-by-frame JS.
(() => {
  if (!window.chrome || !CSS.supports('backdrop-filter','url(#lens)')) return;
  const ns = 'http://www.w3.org/2000/svg';
  function svgNode(name, attrs, parent) {
    const node = document.createElementNS(ns, name);
    for (const [k,v] of Object.entries(attrs)) node.setAttribute(k, v);
    parent.append(node);
    return node;
  }
  const svg = svgNode('svg', {width:0, height:0, 'aria-hidden':true}, document.body);
  svg.style.position = 'fixed';
  const defs = svgNode('defs', {}, svg);
  const surface = document.createElement('canvas');
  const ctx = surface.getContext('2d');

  // The R/G channels encode offsets along the outward normal of a rounded rect.
  function lens(w, h, r) {
    surface.width = w;
    surface.height = h;
    const inset = Math.min(12, r * .38);
    const pixels = ctx.createImageData(w,h);
    const data = pixels.data;
    const halfX = w/2 - r, halfY = h/2 - r;
    for (let y=0, p=0; y<h; y++) {
      for (let x=0; x<w; x++, p+=4) {
        const u=x+.5-w/2, v=y+.5-h/2;
        const nx=Math.max(Math.abs(u)-halfX,0) * Math.sign(u);
        const ny=Math.max(Math.abs(v)-halfY,0) * Math.sign(v);
        const d=Math.hypot(nx,ny);
        const t=Math.max(0, Math.min(1, (r-d)/inset));
        // A convex edge bends light most at grazing angles.
        const tilt=Math.asin((1-t)**2);
        const shift= Math.tan(tilt - Math.asin(Math.sin(tilt)/1.5)) * 109 / (d||1);
        data[p] = 127.5 - nx*shift;
        data[p+1] = 127.5 - ny*shift;
        // B stores a feathered mask for the frosted core.
        data[p+2] = 255 * Math.min(1,t*1.5)**2;
        data[p+3] = 255;
      }
    }
    ctx.putImageData(pixels,0,0);
    return surface.toDataURL();
  }
  document.querySelectorAll('[data-glass]').forEach((el,index) => {
    const id = 'edge'+index;
    const filter=svgNode('filter', {id, x:0, y:0, width:'100%', height:'100%', 'color-interpolation-filters':'sRGB'}, defs);
    const map=svgNode('feImage', {result:'offsets', x:0, y:0, width:'100%',height:'100%',preserveAspectRatio:'none'}, filter);
    svgNode('feColorMatrix', {in:'offsets', type:'matrix', values:'0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 1 0 0', result:'core'},filter);
    svgNode('feGaussianBlur',{in:'SourceGraphic',stdDeviation:el.dataset.glass || 13,edgeMode:'duplicate',result:'haze'},filter);
    svgNode('feDisplacementMap', {in:'SourceGraphic', in2:'offsets', xChannelSelector:'R', yChannelSelector:'G', scale:60,result:'bent'}, filter);
    svgNode('feComposite',{in:'haze',in2:'core',operator:'in',result:'frost'},filter);
    svgNode('feComposite',{in:'frost',in2:'bent',operator:'over'},filter);
    const observer = new ResizeObserver(() => {
      const w=el.offsetWidth,h=el.offsetHeight;
      if (!w || !h) return;
      const r=Math.min(w/2,h/2,parseFloat(getComputedStyle(el).borderTopLeftRadius));
      map.setAttribute('width',w);
      map.setAttribute('height',h);
      map.setAttribute('href',lens(w,h,r));
      el.style.setProperty('--optics','blur(1.1px) saturate(1.6) url(#'+id+')');
    });
    observer.observe(el);
  });
})();
