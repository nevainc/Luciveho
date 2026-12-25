export const icons = {
  "check": "<path d=\"m5.4 12.2 4.3 4.4 9-9.5\"/>",
  "down": "<path d=\"m6 9 6 6 6-6\"/>",
  "past": "<path d=\"M3 11a9 9 0 1 1 2.45 7.24M3 5.3v6.2h6.2M12 7v5l3.2 2\"/>",
  "min": "<path d=\"M5 12h14\"/>",
  "max": "<rect x=\"5\" y=\"5\" width=\"14\" height=\"14\" rx=\"1\"/>",
  "x": "<path d=\"m5 5 14 14m0-14L5 19\"/>",
  "grid": "<rect x=\"3\" y=\"3\" width=\"8\" height=\"8\" rx=\"2.1\" fill=\"currentColor\" stroke=\"none\"/><rect x=\"3\" y=\"13\" width=\"8\" height=\"8\" rx=\"2.1\" fill=\"currentColor\" stroke=\"none\"/><rect x=\"13\" y=\"3\" width=\"8\" height=\"8\" rx=\"2.1\" fill=\"currentColor\" stroke=\"none\"/><rect x=\"13\" y=\"13\" width=\"8\" height=\"8\" rx=\"2.1\" fill=\"currentColor\" stroke=\"none\"/>",
  "photo": "<rect x=\"2.5\" y=\"4.25\" width=\"19\" height=\"15.5\" rx=\"3\"/><circle cx=\"8\" cy=\"9.5\" r=\"1.7\" fill=\"currentColor\" stroke=\"none\"/><path d=\"m3.3 18 5-4.9q.9-.8 1.8 0l1.9 1.8 4.1-4.15q.9-.9 1.8 0l3.6 3.75\"/>",
  "video": "<rect x=\"2.1\" y=\"5.25\" width=\"13.7\" height=\"13.5\" rx=\"3\"/><path d=\"m16 10 4.65-3.1q1.25-.8 1.25.65v8.9q0 1.45-1.25.65L16 14\"/>",
  "zoomout": "<circle cx=\"10.25\" cy=\"10.25\" r=\"7.25\"/><path d=\"m16 16 5 5M7 10.25h6.5\"/>",
  "zoomin": "<circle cx=\"10.25\" cy=\"10.25\" r=\"7.25\"/><path d=\"m16 16 5 5M7 10.25h6.5m-3.25-3.25v6.5\"/>",
  "filter": "<path d=\"M3 7h3m5 0h10M3 17h10m5 0h3\"/><circle cx=\"8.5\" cy=\"7\" r=\"2.5\"/><circle cx=\"15.5\" cy=\"17\" r=\"2.5\"/>",
  "select": "<circle cx=\"12\" cy=\"12\" r=\"9.4\"/><path d=\"m8 12.1 2.65 2.7 5.5-5.8\"/>",
  "live": "<circle cx=\"12\" cy=\"12\" r=\"10.4\" stroke-dasharray=\".32 2.65\"/><circle cx=\"12\" cy=\"12\" r=\"7.4\" stroke-width=\"1.15\"/><circle cx=\"12\" cy=\"12\" r=\"4.8\" stroke-width=\"1.15\"/>",
  "play": "<path fill=\"currentColor\" stroke=\"none\" d=\"M5 4.6q0-3.6 3-1.8l12.3 7.5q2.7 1.7 0 3.4L8 21.2q-3 1.8-3-1.8Z\"/>",
  "copy": "<path d=\"M12 2.5V15m-4.7-4.6L12 15l4.7-4.6M3.3 14.3v3.6q0 2.7 2.7 2.7h12q2.7 0 2.7-2.7v-3.6\"/>",
  "left": "<path d=\"m14.8 5-7 7 7 7\"/>",
  "info": "<circle cx=\"12\" cy=\"12\" r=\"9.35\"/><path d=\"M11 11.3h1.35v5.1M11 16.4h2.7\"/><circle cx=\"12\" cy=\"7.6\" r=\"1.15\" fill=\"currentColor\" stroke=\"none\"/>",
  "right": "<path d=\"m9.2 5 7 7-7 7\"/>"
} as const;
export type IconName = keyof typeof icons;
