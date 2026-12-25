package it.golovchenko.cogitata;

import android.content.ContentResolver;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;

/** Folders as Android gives them: trees of documents, each opened to us by the reader. */
final class TreeFolders implements Folders {
    private final ContentResolver resolver;

    TreeFolders(ContentResolver resolver) {
        this.resolver = resolver;
    }

    @Override
    public void list(String tree, String folder, Each each) {
        Uri top = Uri.parse(tree);
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(top,
                folder == null ? DocumentsContract.getTreeDocumentId(top) : folder);
        String[] wanted = {Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE};
        try (Cursor cursor = resolver.query(children, wanted, null, null, null)) {
            boolean more = true;
            while (more && cursor != null && cursor.moveToNext()) {
                String id = cursor.getString(0);
                more = each.is(id, cursor.getString(1), Document.MIME_TYPE_DIR.equals(cursor.getString(2)),
                        DocumentsContract.buildDocumentUriUsingTree(top, id).toString());
            }
        }
    }
}
