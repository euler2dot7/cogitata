package it.golovchenko.cogitata;

import android.os.ParcelFileDescriptor;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructStat;

/**
 * What can be asked of an open file from Android 5.0 on: whether it is a plain file, and when
 * it was last written. A system before 5.0 never loads this class.
 */
final class Handles {
    private Handles() {}

    /** Whether it is a plain file, that can be read where it is. */
    static boolean plain(ParcelFileDescriptor file) throws Exception {
        return OsConstants.S_ISREG(Os.fstat(file.getFileDescriptor()).st_mode);
    }

    /** How long the file is, and when it was last written, in seconds. */
    static long[] lengthAndTime(ParcelFileDescriptor file) throws Exception {
        StructStat is = Os.fstat(file.getFileDescriptor());
        return new long[] {is.st_size, is.st_mtime};
    }
}
