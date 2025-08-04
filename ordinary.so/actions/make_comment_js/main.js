export function main(params, claims) {
    const post = Ordinary.getPostContent(8, params.post_uuid);

    console.log(params.body);

    if (post) {
        const uuid = Ordinary.insertCommentModel({
            reference: params.post_uuid,
            body: params.body,
            author: claims.user
        });

        Ordinary.queryCommentModel(1, 2, params.post_uuid);

        return uuid;
    }


    throw new Error(`no post matching uuid: ${params.post_uuid}`);
}
