/* For `draw` on Android before 5.0 only. A program made by Rust sets up a signal when it
   starts, by a function that those systems had under another name. (The app's library
   does not start so, and needs none of this.) */
typedef void (*handler)(int);
handler bsd_signal(int, handler);
handler signal(int number, handler wanted) { return bsd_signal(number, wanted); }
